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

/** SAF-backed shared source library. The Activity and :mcp service use the
 * same persisted tree grant, not a private copy of effect source. */
final class EffectFiles {
    static final String AUTH = "com.android.externalstorage.documents";
    static final String TREE = "primary:exocore/ExoMotion/effects";
    static final int PICK = 4861, EXPORT = 4862;
    static final int ACCESS = Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
    static final int MAX_FILE=2*1024*1024, MAX_TOTAL=16*1024*1024, MAX_EFFECTS=64;
    final Context context;
    private byte[] pendingExport;
    private boolean storagePromptOpen;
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
            if(p.isReadPermission()&&p.isWritePermission()&&allowed(p.getUri())){
                String id=DocumentsContract.getTreeDocumentId(p.getUri());
                Uri doc=DocumentsContract.buildDocumentUriUsingTree(p.getUri(),id);
                // Prefer a dedicated parent if granted, so a deleted nested folder can be recreated.
                // Stale grants may persist after a folder is deleted; do not mistake them for access.
                try(Cursor c=resolver().query(doc,new String[]{Document.COLUMN_MIME_TYPE},null,null,null)){
                    if(c!=null&&c.moveToFirst()&&Document.MIME_TYPE_DIR.equals(c.getString(0))&&id.length()<length){
                        best=p.getUri();length=id.length();
                    }
                }catch(RuntimeException inaccessible){/* revoked or missing document */}
            }
        }
        if(best!=null)return best;
        throw new IOException("EFFECTS_ACCESS_REQUIRED: Allow access once to the exocore folder.");
    }
    /** A parent tree grant lets us create missing ExoMotion/effects folders automatically. */
    private Uri root(Uri tree)throws IOException{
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
            current=found==null?create(current,Document.MIME_TYPE_DIR,part):found.uri;
            id+="/"+part;
            if(!id.equals(DocumentsContract.getDocumentId(current)))throw new IOException("Storage provider returned an unexpected directory");
        }
        return current;
    }
    void ensureAccess(){
        if(!(context instanceof Activity))return;
        try{grant();return;}catch(IOException ignored){}
        Activity a=(Activity)context;
        a.runOnUiThread(()->{
            if(storagePromptOpen)return;
            try{
                Intent pick=new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                pick.addFlags(ACCESS|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION|Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
                pick.putExtra(DocumentsContract.EXTRA_INITIAL_URI,DocumentsContract.buildDocumentUri(AUTH,"primary:exocore"));
                storagePromptOpen=true;
                Toast.makeText(a,"Allow exocore once (create it if missing). ExoMotion creates effects automatically.",Toast.LENGTH_LONG).show();
                a.startActivityForResult(pick,PICK);
            }catch(RuntimeException e){storagePromptOpen=false;Toast.makeText(a,"Cannot open storage permission",Toast.LENGTH_LONG).show();}
        });
    }
    void exportPackage(byte[] bytes,String name){
        if(!(context instanceof Activity)||bytes.length>MAX_TOTAL||!safe(name)||!name.endsWith(".exoplugins"))return;
        Activity a=(Activity)context;
        a.runOnUiThread(()->{
            if(pendingExport!=null){Toast.makeText(a,"Finish the current export first",Toast.LENGTH_SHORT).show();return;}
            pendingExport=bytes;
            Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/zip");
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
                if(flags!=ACCESS)throw new IOException("Read and write access required");
                resolver().takePersistableUriPermission(u,flags);
                new Thread(()->{
                    String status;
                    try(RandomAccessFile lock=new RandomAccessFile(localLock(),"rw");FileLock ignored=lock.getChannel().lock()){
                        root(grant());status="Effects folder ready";
                    }catch(Exception e){status="Effects storage unavailable: "+e.getMessage();}
                    final String msg=status;
                    ((Activity)context).runOnUiThread(()->Toast.makeText(context,msg,Toast.LENGTH_LONG).show());
                },"Effect storage setup").start();
            }catch(Exception e){Toast.makeText(context,"Effects storage not connected: "+e.getMessage(),Toast.LENGTH_LONG).show();}
        }else if(request==EXPORT){
            byte[] b=pendingExport;pendingExport=null;
            Uri u=data==null?null:data.getData();
            if(result!=Activity.RESULT_OK||u==null||b==null)return;
            new Thread(()->{
                String status;
                try(OutputStream out=resolver().openOutputStream(u,"wt")){
                    if(out==null)throw new IOException("No output stream");out.write(b);out.flush();status="Effect package exported";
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
    String scan(){
        try(RandomAccessFile lock=new RandomAccessFile(localLock(),"rw");FileLock ignored=lock.getChannel().lock()){
            Uri t=grant();JSONArray folders=new JSONArray(),errors=new JSONArray();int total=0;
            for(Item folder:children(t,root(t))){
                if(!folder.dir()||folder.name.startsWith("."))continue;
                if(folders.length()>=MAX_EFFECTS)throw new IOException("Installed source count limit");
                try{
                    if(!safe(folder.name))throw new IOException("Unsafe folder");
                    JSONObject files=new JSONObject();
                    for(Item item:children(t,folder.uri)){
                        if(item.dir()||!safe(item.name)||files.has(item.name)||files.length()>=6)throw new IOException("Invalid source documents");
                        byte[] b=read(item.uri);total+=b.length;if(total>MAX_TOTAL)throw new IOException("Installed source budget exceeded");
                        files.put(item.name,Base64.encodeToString(b,Base64.NO_WRAP));
                    }
                    folders.put(new JSONObject().put("folder",folder.name).put("files",files));
                }catch(Exception e){errors.put(folder.name+": "+e.getMessage());}
                if(total>MAX_TOTAL)throw new IOException("Installed source budget exceeded");
            }
            return new JSONObject().put("folders",folders).put("errors",errors).toString();
        }catch(Exception e){return "!"+e.getMessage();}
    }
    private Uri create(Uri parent,String mime,String name)throws IOException{
        Uri u=DocumentsContract.createDocument(resolver(),parent,mime,name);
        if(u==null)throw new IOException("Could not create "+name);
        try(Cursor c=resolver().query(u,new String[]{Document.COLUMN_DISPLAY_NAME},null,null,null)){
            if(c==null||!c.moveToFirst()||!name.equals(c.getString(0))){DocumentsContract.deleteDocument(resolver(),u);throw new IOException("Document name changed unexpectedly");}
        }
        return u;
    }
    private Uri rename(Uri u,String name)throws IOException{
        Uri v=DocumentsContract.renameDocument(resolver(),u,name);
        if(v==null)throw new IOException("Storage provider cannot rename effect folder");
        return v;
    }
    private void delete(Uri uri)throws IOException{if(!DocumentsContract.deleteDocument(resolver(),uri))throw new IOException("Could not remove temporary source");}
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
    private static final class Swap{String folder;Uri staged,backup,installed;Swap(String folder){this.folder=folder;}}
    String install(byte[] archive,String expected){
        List<Swap> swaps=new ArrayList<>();
        try(RandomAccessFile lock=new RandomAccessFile(localLock(),"rw");FileLock ignored=lock.getChannel().lock()){
            Uri t=grant(),root=root(t);Map<String,Map<String,byte[]>> groups=decode(archive);JSONObject prior=new JSONObject(expected);
            Map<String,Item> existing=new HashMap<>();
            for(Item i:children(t,root))existing.put(i.name.toLowerCase(Locale.ROOT),i);
            try{
                for(Map.Entry<String,Map<String,byte[]>> group:groups.entrySet()){
                    String folder=group.getKey();Item old=existing.get(folder.toLowerCase(Locale.ROOT));
                    JSONObject match=prior.optJSONObject(folder);
                    if(old!=null){
                        if(match==null||!old.dir()||!old.name.equals(folder))throw new IOException("Existing folder conflict");
                        Item manifest=null;for(Item i:children(t,old.uri))if("effect.json".equals(i.name)&&!i.dir())manifest=i;
                        if(manifest==null)throw new IOException("Previous manifest missing");
                        JSONObject actual=new JSONObject(new String(read(manifest.uri),java.nio.charset.StandardCharsets.UTF_8));
                        if(!match.getString("id").equals(actual.getString("id"))||match.getInt("versionCode")!=actual.getInt("versionCode"))throw new IOException("Effect source changed; refresh before update");
                    }else if(match!=null)throw new IOException("Previous source disappeared");
                    Swap s=new Swap(folder);swaps.add(s);
                    s.staged=create(root,Document.MIME_TYPE_DIR,".install-"+UUID.randomUUID());
                    for(Map.Entry<String,byte[]> file:group.getValue().entrySet()){
                        Uri dest=create(s.staged,file.getKey().endsWith(".webp")?"image/webp":(file.getKey().endsWith(".jpg")||file.getKey().endsWith(".jpeg"))?"image/jpeg":file.getKey().endsWith(".png")?"image/png":"application/octet-stream",file.getKey());
                        try(OutputStream out=resolver().openOutputStream(dest,"wt")){if(out==null)throw new IOException("Write stream unavailable");out.write(file.getValue());}
                        if(!Arrays.equals(file.getValue(),read(dest)))throw new IOException("Source readback mismatch");
                    }
                }
                for(Swap s:swaps){
                    Item old=existing.get(s.folder.toLowerCase(Locale.ROOT));
                    if(old!=null)s.backup=rename(old.uri,".previous-"+UUID.randomUUID());
                    s.installed=rename(s.staged,s.folder);s.staged=null;
                }
            }catch(Exception failed){
                Collections.reverse(swaps);
                for(Swap s:swaps){
                    try{if(s.installed!=null)delete(s.installed);if(s.backup!=null)rename(s.backup,s.folder);if(s.staged!=null)delete(s.staged);}
                    catch(Exception rollback){return "!Install rollback requires manual folder recovery";}
                }
                return "!"+failed.getMessage();
            }
            for(Swap s:swaps)if(s.backup!=null){try{delete(s.backup);}catch(Exception cleanup){/* working source is committed; recover hidden temporary file manually */}}
            return "";
        }catch(Exception e){return "!"+e.getMessage();}
    }
}
