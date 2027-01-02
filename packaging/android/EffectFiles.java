package com.exomotion;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.UriPermission;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.util.Base64;
import android.widget.Toast;
import org.json.JSONObject;
import org.json.JSONArray;
import java.io.*;
import java.nio.channels.FileLock;
import java.util.*;
import java.util.zip.*;

/** App-private source library. Both processes share files/effects. SAF is
 * used only for legacy copy, explicit package import and export. */
final class EffectFiles {
    static final String AUTH = "com.android.externalstorage.documents";
    static final String TREE = "primary:exocore/ExoMotion/effects";
    static final int PICK = 4861, EXPORT = 4862;
    static final int ACCESS = Intent.FLAG_GRANT_READ_URI_PERMISSION;
    static final int MAX_FILE=2*1024*1024, MAX_TOTAL=16*1024*1024, MAX_EFFECTS=64;
    final Context context;
    private byte[] pendingExport;
    private boolean pendingVoiceExport;
    private boolean storagePromptOpen;
    // Native schema/thumbnail/WGSL validator, independent of GPU and store locks.
    private static native String validateLegacy(String folder,String[] names,byte[][] payloads);
    private boolean legacyAttempted;
    private String migrationWarning;
    EffectFiles(Context context) { this.context=context; }
    static boolean allowed(Uri u) {
        return u!=null && AUTH.equals(u.getAuthority()) && DocumentsContract.isTreeUri(u)
                && allowedTree(DocumentsContract.getTreeDocumentId(u));
    }
    /** Accept only this app's exact path or either of its dedicated parent directories.
     * The external-storage root and unrelated folders are never granted to the app. */
    static boolean allowedTree(String id) {
        return TREE.equals(id) || "primary:exocore/ExoMotion".equals(id) || "primary:exocore".equals(id);
    }
    private ContentResolver resolver(){return context.getContentResolver();}
    private Uri grant() throws IOException {
        Uri best=null;int length=Integer.MAX_VALUE;
        for(UriPermission p:resolver().getPersistedUriPermissions()){
            if(p.isReadPermission()&&allowed(p.getUri())){
                String id=DocumentsContract.getTreeDocumentId(p.getUri());
                Uri doc=DocumentsContract.buildDocumentUriUsingTree(p.getUri(),id);
                // Prefer a dedicated parent if granted so nested files can be located.
                // Stale grants may persist after a folder is deleted; do not mistake them for access.
                try(Cursor c=resolver().query(doc,new String[]{Document.COLUMN_MIME_TYPE},null,null,null)){
                    if(c!=null&&c.moveToFirst()&&Document.MIME_TYPE_DIR.equals(c.getString(0))&&id.length()<length){
                        best=p.getUri();length=id.length();
                    }
                }catch(RuntimeException inaccessible){/* revoked or missing document */}
            }
        }
        return best; // no shared-storage permission is required for new effects.
    }
    /** Read only the old dedicated source tree. Do not recreate shared folders. */
    private Uri legacyRoot(Uri tree)throws IOException{
        String id=DocumentsContract.getTreeDocumentId(tree);
        if(!allowedTree(id))throw new IOException("Unrelated effect storage tree");
        Uri current=DocumentsContract.buildDocumentUriUsingTree(tree,id);
        if(TREE.equals(id))return current;
        String remaining=TREE.substring(id.length()+1);
        for(String part:remaining.split("/")){
            Item found=null;
            for(Item item:children(tree,current)){
                if(item.name.equalsIgnoreCase(part)){
                    if(found!=null||!item.name.equals(part)||!item.dir())throw new IOException("Effect storage folder conflict: "+part);
                    found=item;
                }
            }
            if(found==null)return null;
            current=found.uri;
            id+="/"+part;
            if(!id.equals(DocumentsContract.getDocumentId(current)))throw new IOException("Storage provider returned an unexpected directory");
        }
        return current;
    }
    // Explicit legacy import. Clean installs never display a storage picker.
    void ensureAccess(){
        if(!(context instanceof Activity))return;
        Activity a=(Activity)context;
        a.runOnUiThread(()->{
            if(storagePromptOpen)return;
            try{
                Intent pick=new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                pick.addFlags(ACCESS|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION|Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
                pick.putExtra(DocumentsContract.EXTRA_INITIAL_URI,DocumentsContract.buildDocumentUri(AUTH,"primary:exocore"));
                storagePromptOpen=true;
                Toast.makeText(a,"Select the old exocore folder to copy effects. Original files are retained.",Toast.LENGTH_LONG).show();
                a.startActivityForResult(pick,PICK);
            }catch(RuntimeException e){storagePromptOpen=false;Toast.makeText(a,"Cannot open old effects folder",Toast.LENGTH_LONG).show();}
        });
    }
    void exportPackage(byte[] bytes,String name){
        exportDocument(bytes,name,false);
    }
    void exportVoiceBackup(byte[] bytes,String name){
        exportDocument(bytes,name,true);
    }
    private void exportDocument(byte[] bytes,String name,boolean voice){
        if(!(context instanceof Activity)||bytes.length>(voice?131072:MAX_TOTAL)||!safe(name)||!name.endsWith(voice?".exovoice":".exoplugins"))return;
        Activity a=(Activity)context;
        a.runOnUiThread(()->{
            if(pendingExport!=null){Toast.makeText(a,"Finish the current export first",Toast.LENGTH_SHORT).show();return;}
            pendingExport=bytes; pendingVoiceExport=voice;
            Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(voice?"application/octet-stream":"application/zip");
            i.putExtra(Intent.EXTRA_TITLE,name);
            try{a.startActivityForResult(i,EXPORT);}catch(RuntimeException e){pendingExport=null;Toast.makeText(a,"Cannot open export picker",Toast.LENGTH_LONG).show();}
        });
    }
    void result(int request,int result,Intent data){
        if(request==PICK){
            storagePromptOpen=false;
            if(result!=Activity.RESULT_OK)return;
            try{
                Uri u=data==null?null:data.getData();
                if(!allowed(u))throw new IOException("Allow exocore or exocore/ExoMotion.");
                int flags=data.getFlags() & ACCESS;
                if(flags!=ACCESS)throw new IOException("Read access required");
                resolver().takePersistableUriPermission(u,flags);
                new Thread(()->{
                    String status;
                    synchronized(EffectFiles.this){
                        try(RandomAccessFile lock=new RandomAccessFile(localLock(),"rw");FileLock ignored=lock.getChannel().lock()){
                            status=migrateLegacy(true);
                        }catch(Exception e){status="Legacy copy unavailable: "+e.getMessage();}
                    }
                    final String msg=status;
                    ((Activity)context).runOnUiThread(()->Toast.makeText(context,msg,Toast.LENGTH_LONG).show());
                },"Effect storage setup").start();
            }catch(Exception e){Toast.makeText(context,"Effects storage not connected: "+e.getMessage(),Toast.LENGTH_LONG).show();}
        }else if(request==EXPORT){
            byte[] b=pendingExport;pendingExport=null;
            boolean voice=pendingVoiceExport;pendingVoiceExport=false;
            Uri u=data==null?null:data.getData();
            if(result!=Activity.RESULT_OK||u==null||b==null)return;
            new Thread(()->{
                String status;
                try(OutputStream out=resolver().openOutputStream(u,"wt")){
                    if(out==null)throw new IOException("No output stream");out.write(b);out.flush();status=voice?"Encrypted voice backup exported":"Effect package exported";
                }catch(Exception e){status="Export failed: "+e.getMessage();}
                final String msg=status;((Activity)context).runOnUiThread(()->Toast.makeText(context,msg,Toast.LENGTH_LONG).show());
            },"Effect package export").start();
        }
    }
    private static boolean safe(String s){return s!=null && s.length()>0 && s.length()<=80 && !s.startsWith(".")&&!s.endsWith(".")&&!s.contains("..")&&s.matches("[a-zA-Z0-9_.-]+");}
    private static final class Item{
        final String name,mime;final Uri uri;
        Item(String n,String m,Uri u){name=n;mime=m;uri=u;}
        boolean dir(){return Document.MIME_TYPE_DIR.equals(mime);}
    }
    private List<Item> children(Uri tree,Uri folder) throws IOException{
        Uri list=DocumentsContract.buildChildDocumentsUriUsingTree(tree,DocumentsContract.getDocumentId(folder));
        ArrayList<Item> items=new ArrayList<>();
        try(Cursor c=resolver().query(list,new String[]{Document.COLUMN_DOCUMENT_ID,Document.COLUMN_DISPLAY_NAME,Document.COLUMN_MIME_TYPE},null,null,null)){
            if(c==null)throw new IOException("Effects storage unavailable");
            while(c.moveToNext()){
                if(items.size()>=512)throw new IOException("Too many documents in effects folder");
                items.add(new Item(c.getString(1),c.getString(2),DocumentsContract.buildDocumentUriUsingTree(tree,c.getString(0))));
            }
        }return items;
    }
    private byte[] read(Uri u) throws IOException{
        try(InputStream in=resolver().openInputStream(u);ByteArrayOutputStream out=new ByteArrayOutputStream()){
            if(in==null)throw new IOException("Missing source document");byte[] block=new byte[16384];int n;
            while((n=in.read(block))!=-1){if(out.size()+n>MAX_FILE)throw new IOException("Effect file too large");out.write(block,0,n);}
            return out.toByteArray();
        }
    }
    private File localLock(){return new File(context.getFilesDir(),"effects-source.lock");}
    private File privateRoot()throws IOException{return PrivateEffectStorage.root(context.getFilesDir());}
    private File migrationMarker(){return new File(context.getFilesDir(),"legacy-effects-migration-v1");}
    private static String manifestId(String folder,Map<String,byte[]> files)throws Exception{
        byte[] bytes=files.get("effect.json");if(bytes==null)throw new IOException("Missing effect.json");
        JSONObject manifest=new JSONObject(new String(bytes,java.nio.charset.StandardCharsets.UTF_8));
        String id=manifest.getString("id");
        if(!safe(id)||!folder.equals(manifest.getString("folderName")))throw new IOException("Invalid effect ID or folderName");
        return id;
    }
    /** One-time non-destructive copy of already granted legacy files. Conflicting
     * or invalid old sources are preserved in place. The old tree is never read
     * for active rendering or new saves. Marker prevents deleted private effects
     * from reappearing on normal restart. */
    private String migrateLegacy(boolean explicit)throws IOException{
        if(!explicit&&legacyAttempted)return "Legacy migration already checked";
        legacyAttempted=true;
        if(!explicit&&migrationMarker().exists()){
            byte[] data=PrivateEffectStorage.read(migrationMarker());
            String previous=new String(data,java.nio.charset.StandardCharsets.UTF_8);
            if(!previous.isEmpty())migrationWarning=previous;
            return "Legacy migration already checked";
        }
        Uri tree=grant();
        if(tree==null)return "No accessible legacy effects. App storage is ready.";
        Uri old=legacyRoot(tree);
        if(old==null){finishMigration("");return "No legacy effects folder";}
        try{
            File root=privateRoot();Map<String,File> present=PrivateEffectStorage.existing(root);
            Map<String,Map<String,byte[]>> groups=new LinkedHashMap<>();Set<String> ids=new HashSet<>();
            int total=0, count=0;List<String> warnings=new ArrayList<>();
            for(File item:present.values()){
                if(!item.isDirectory())continue;count++;
                try{
                    Map<String,byte[]> files=PrivateEffectStorage.files(item);
                    total=Math.addExact(total,PrivateEffectStorage.bytes(files));
                    ids.add(manifestId(item.getName(),files));
                }catch(Exception e){warnings.add("Existing "+item.getName()+": "+e.getMessage());}
            }
            int legacyCount=0, legacyBytes=0, identical=0;Set<String> oldNames=new HashSet<>();
            for(Item folder:children(tree,old)){
                if(!folder.dir()||folder.name.startsWith("."))continue;
                if(++legacyCount>MAX_EFFECTS)throw new IOException("Legacy source count exceeds limit; original files retained");
                try{
                    if(!safe(folder.name)||!oldNames.add(PrivateEffectStorage.fold(folder.name)))throw new IOException("Unsafe/duplicate legacy folder name");
                    Map<String,byte[]> files=new LinkedHashMap<>();Set<String> names=new HashSet<>();
                    for(Item item:children(tree,folder.uri)){
                        if(item.dir()||!safe(item.name)||!names.add(PrivateEffectStorage.fold(item.name))||files.size()>=PrivateEffectStorage.MAX_FILES)
                            throw new IOException("Invalid legacy source documents");
                        byte[] bytes=read(item.uri);legacyBytes=Math.addExact(legacyBytes,bytes.length);
                        if(legacyBytes>MAX_TOTAL)throw new IOException("Legacy source budget exceeded");
                        files.put(item.name,bytes);
                    }
                    String id=manifestId(folder.name,files);
                    String validation=validateLegacy(folder.name,files.keySet().toArray(new String[0]),files.values().toArray(new byte[0][]));
                    if(validation==null||!validation.isEmpty())throw new IOException(validation==null?"Native validation unavailable":validation);
                    File dest=present.get(PrivateEffectStorage.fold(folder.name));
                    if(dest!=null){
                        if(dest.getName().equals(folder.name)&&PrivateEffectStorage.same(PrivateEffectStorage.files(dest),files)){identical++;continue;}
                        throw new IOException("Private folder already exists with different contents");
                    }
                    if(ids.contains(id))throw new IOException("Private library already contains this effect ID");
                    int size=PrivateEffectStorage.bytes(files);
                    if(count>=MAX_EFFECTS||Math.addExact(total,size)>MAX_TOTAL)throw new IOException("Private library budget exceeded");
                    ids.add(id);count++;total+=size;groups.put(folder.name,files);
                }catch(Exception e){warnings.add(folder.name+": "+e.getMessage());}
                if(legacyBytes>MAX_TOTAL)throw new IOException("Legacy source budget exceeded; original files retained");
            }
            PrivateEffectStorage.install(root,groups,Collections.emptySet());
            String message="Copied "+groups.size()+" old effects ("+identical+" identical). Originals retained.";
            if(warnings.isEmpty()){finishMigration("");migrationWarning=null;return message;}
            migrationWarning=message+" Skipped "+warnings.size()+" conflicts/invalid sources: "+String.join("; ",warnings);
            if(migrationWarning.length()>4000)migrationWarning=migrationWarning.substring(0,4000)+"…";
            finishMigration(migrationWarning); // manual copy can retry; no automatic reappearance after a nominal copy.
            return migrationWarning;
        }catch(Exception e){migrationWarning="Legacy effects copy incomplete; originals retained: "+e.getMessage();return migrationWarning;}
    }
    private void finishMigration(String warning)throws IOException{
        File marker=migrationMarker();
        File staged=File.createTempFile(".legacy-effects-",".marker",context.getFilesDir());
        try{
            try(FileOutputStream out=new FileOutputStream(staged)){
                out.write(warning.getBytes(java.nio.charset.StandardCharsets.UTF_8));out.getFD().sync();
            }
            java.nio.file.Files.move(staged.toPath(),marker.toPath(),java.nio.file.StandardCopyOption.ATOMIC_MOVE,java.nio.file.StandardCopyOption.REPLACE_EXISTING);
        }finally{if(staged.exists())staged.delete();}
    }
    synchronized String scan(){
        try(RandomAccessFile lock=new RandomAccessFile(localLock(),"rw");FileLock ignored=lock.getChannel().lock()){
            try{migrateLegacy(false);}catch(Exception e){migrationWarning="Legacy effects copy incomplete; originals retained: "+e.getMessage();}
            JSONArray folders=new JSONArray(),errors=new JSONArray();int total=0;
            for(File folder:PrivateEffectStorage.entries(privateRoot())){
                if(!folder.isDirectory()||folder.getName().startsWith("."))continue;
                if(folders.length()>=MAX_EFFECTS)throw new IOException("Installed source count limit");
                try{
                    if(!safe(folder.getName()))throw new IOException("Unsafe folder");
                    JSONObject files=new JSONObject();
                    for(Map.Entry<String,byte[]> file:PrivateEffectStorage.files(folder).entrySet()){
                        byte[] b=file.getValue();total+=b.length;
                        if(total>MAX_TOTAL)throw new IOException("Installed source budget exceeded");
                        files.put(file.getKey(),Base64.encodeToString(b,Base64.NO_WRAP));
                    }
                    folders.put(new JSONObject().put("folder",folder.getName()).put("files",files));
                }catch(Exception e){errors.put(folder.getName()+": "+e.getMessage());}
                if(total>MAX_TOTAL)throw new IOException("Installed source budget exceeded");
            }
            JSONObject snapshot=new JSONObject().put("folders",folders).put("errors",errors);
            if(migrationWarning!=null)snapshot.put("migrationWarning",migrationWarning);
            return snapshot.toString();
        }catch(Exception e){return "!"+e.getMessage();}
    }
    private Map<String,Map<String,byte[]>> decode(byte[] archive)throws IOException{
        if(archive.length>MAX_TOTAL)throw new IOException("Package too large");
        Map<String,Map<String,byte[]>> groups=new LinkedHashMap<>();int total=0;
        try(ZipInputStream z=new ZipInputStream(new ByteArrayInputStream(archive))){
            ZipEntry e;byte[] block=new byte[16384];int entries=0;
            while((e=z.getNextEntry())!=null){
                if(++entries>MAX_EFFECTS*7+1)throw new IOException("Too many entries");
                String name=e.getName();String[] parts=name.split("/",-1);
                if(e.isDirectory())throw new IOException("Unexpected directory entry");
                ByteArrayOutputStream out=new ByteArrayOutputStream();int n;
                while((n=z.read(block))!=-1){total+=n;if(total>MAX_TOTAL||out.size()+n>MAX_FILE)throw new IOException("Expanded package exceeds budget");out.write(block,0,n);}
                if(name.equals("manifest.json"))continue;
                if(parts.length!=3||!parts[0].equals("effects")||!safe(parts[1])||!safe(parts[2]))throw new IOException("Unsafe package path");
                Map<String,byte[]> files=groups.computeIfAbsent(parts[1],k->new LinkedHashMap<>());
                if(files.putIfAbsent(parts[2],out.toByteArray())!=null||files.size()>6||groups.size()>MAX_EFFECTS)throw new IOException("Duplicate or excessive source documents");
            }
        }
        if(groups.isEmpty())throw new IOException("Empty package");
        return groups;
    }
    synchronized String install(byte[] archive,String expected){
        try(RandomAccessFile lock=new RandomAccessFile(localLock(),"rw");FileLock ignored=lock.getChannel().lock()){
            try{migrateLegacy(false);}catch(Exception e){migrationWarning="Legacy copy incomplete: "+e.getMessage();}
            File root=privateRoot();Map<String,Map<String,byte[]>> groups=decode(archive);JSONObject prior=new JSONObject(expected);
            Map<String,File> existing=PrivateEffectStorage.existing(root);Set<String> replacements=new HashSet<>();
            for(String folder:groups.keySet()){
                File old=existing.get(PrivateEffectStorage.fold(folder));JSONObject match=prior.optJSONObject(folder);
                if(old!=null){
                    if(match==null||!old.isDirectory()||!old.getName().equals(folder)||java.nio.file.Files.isSymbolicLink(old.toPath()))throw new IOException("Existing folder conflict");
                    JSONObject actual=new JSONObject(new String(PrivateEffectStorage.read(new File(old,"effect.json")),java.nio.charset.StandardCharsets.UTF_8));
                    if(!match.getString("id").equals(actual.getString("id"))||match.getInt("versionCode")!=actual.getInt("versionCode"))throw new IOException("Effect source changed; refresh before update");
                    replacements.add(folder);
                }else if(match!=null)throw new IOException("Previous source disappeared");
            }
            Set<String> activeIds=new HashSet<>();
            for(File old:existing.values()){
                if(!old.isDirectory()||replacements.contains(old.getName()))continue;
                activeIds.add(manifestId(old.getName(),PrivateEffectStorage.files(old)));
            }
            for(Map.Entry<String,Map<String,byte[]>> group:groups.entrySet())
                if(!activeIds.add(manifestId(group.getKey(),group.getValue())))throw new IOException("Duplicate effect ID");
            PrivateEffectStorage.install(root,groups,replacements);
            return "";
        }catch(Exception e){return "!"+e.getMessage();}
    }
}
