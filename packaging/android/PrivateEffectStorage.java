package com.exomotion;

import java.io.*;
import java.nio.file.*;
import java.util.*;

/** File-only portion of Android's app-owned effect store. Callers hold the
 * same interprocess lock for scans, imports and legacy migration. */
final class PrivateEffectStorage {
    static final int MAX_FILE=2*1024*1024, MAX_TOTAL=16*1024*1024, MAX_EFFECTS=64, MAX_FILES=6;
    static boolean safe(String s) {
        return s!=null && s.length()>0 && s.length()<=80 && !s.startsWith(".")
                && !s.endsWith(".") && !s.contains("..") && s.matches("[a-zA-Z0-9_.-]+");
    }
    static File root(File filesDir)throws IOException {
        File root=new File(filesDir,"effects");
        if(!root.isDirectory()&&!root.mkdirs()&&!root.isDirectory())throw new IOException("Cannot create app effects folder");
        if(Files.isSymbolicLink(root.toPath())||!root.isDirectory())throw new IOException("Invalid app effects folder");
        return root;
    }
    static File[] entries(File dir)throws IOException {
        if(Files.isSymbolicLink(dir.toPath())||!dir.isDirectory())throw new IOException("Invalid source folder");
        // Stream enumeration to bound the allocation for damaged/malicious data.
        List<File> list=new ArrayList<>();
        try(DirectoryStream<Path> stream=Files.newDirectoryStream(dir.toPath())){
            for(Path p:stream){
                if(list.size()>=512)throw new IOException("Too many documents in "+dir.getName());
                list.add(p.toFile());
            }
        }
        list.sort(Comparator.comparingLong(File::lastModified).reversed().thenComparing(File::getName));
        return list.toArray(new File[0]);
    }
    static byte[] read(File file)throws IOException {
        if(Files.isSymbolicLink(file.toPath())||!file.isFile()||file.length()>MAX_FILE)
            throw new IOException("Source document invalid or too large");
        try(InputStream in=new FileInputStream(file); ByteArrayOutputStream out=new ByteArrayOutputStream()){
            byte[] block=new byte[16384]; int n;
            while((n=in.read(block))!=-1){
                if(out.size()+n>MAX_FILE)throw new IOException("Effect file too large");
                out.write(block,0,n);
            }
            return out.toByteArray();
        }
    }
    static Map<String,byte[]> files(File folder)throws IOException {
        Map<String,byte[]> result=new LinkedHashMap<>(); Set<String> names=new HashSet<>();
        for(File file:entries(folder)){
            String name=file.getName();
            if(!safe(name)||result.size()>=MAX_FILES||!names.add(fold(name)))throw new IOException("Unsafe or excessive source documents");
            result.put(name,read(file));
        }
        if(!result.containsKey("effect.json"))throw new IOException("Missing effect.json");
        return result;
    }
    static boolean same(Map<String,byte[]> a,Map<String,byte[]> b){
        return a.size()==b.size()&&a.entrySet().stream().allMatch(e->Arrays.equals(e.getValue(),b.get(e.getKey())));
    }
    static String fold(String s){return s.toLowerCase(Locale.ROOT);}
    static int bytes(Map<String,byte[]> files){int total=0;for(byte[] b:files.values())total=Math.addExact(total,b.length);return total;}
    static void writeVerified(File dest,byte[] bytes)throws IOException {
        if(bytes.length>MAX_FILE||!dest.createNewFile())throw new IOException("Cannot stage source file");
        try(FileOutputStream out=new FileOutputStream(dest)){out.write(bytes);out.getFD().sync();}
        if(!Arrays.equals(bytes,read(dest)))throw new IOException("Source readback mismatch");
    }
    private static void move(File from,File to)throws IOException{
        // Both paths are under the app-owned root; never replace unknown paths.
        if(Files.exists(to.toPath(),LinkOption.NOFOLLOW_LINKS))throw new IOException("Destination conflict: "+to.getName());
        Files.move(from.toPath(),to.toPath(),StandardCopyOption.ATOMIC_MOVE);
    }
    private static void removeTree(File path)throws IOException{
        if(!Files.exists(path.toPath(),LinkOption.NOFOLLOW_LINKS))return;
        if(!Files.isSymbolicLink(path.toPath())&&path.isDirectory())for(File child:entries(path))removeTree(child);
        Files.delete(path.toPath());
    }
    static Map<String,File> existing(File root)throws IOException {
        Map<String,File> map=new HashMap<>();
        for(File child:entries(root)){
            String name=child.getName();
            if(name.startsWith("."))continue;
            if(map.put(fold(name),child)!=null)throw new IOException("Case-insensitive source folder conflict");
        }
        return map;
    }
    private static final class Swap {
        File dest,stage,backup;boolean installed;
        Swap(File dest,File stage){this.dest=dest;this.stage=stage;}
    }
    /** Validate/stage every new source, then rename on the same volume. Roll
     * back visible names if any move fails. Caller verifies matching old IDs. */
    static void install(File root,Map<String,Map<String,byte[]>> groups,Set<String> expected)throws IOException{
        if(groups.isEmpty())return;
        Map<String,File> existing=existing(root);Set<String> groupNames=new HashSet<>();
        List<Swap> swaps=new ArrayList<>();int total=0,activeCount=0;
        // Recompute the active budget under the cross-process lock, not just
        // the caller's earlier Rust snapshot. A simultaneous editor save may
        // have added a different source between preflight and commit.
        for(File old:existing.values()){
            if(!old.isDirectory()||expected.contains(old.getName()))continue;
            total=Math.addExact(total,bytes(files(old)));
            if(++activeCount>MAX_EFFECTS||total>MAX_TOTAL)throw new IOException("Installed source budget exceeded");
        }
        try {
            for(Map.Entry<String,Map<String,byte[]>> group:groups.entrySet()){
                String name=group.getKey(); Map<String,byte[]> files=group.getValue(); File old=existing.get(fold(name));
                if(!safe(name)||!groupNames.add(fold(name))||groupNames.size()+activeCount>MAX_EFFECTS
                    ||files.size()>MAX_FILES||!files.containsKey("effect.json"))throw new IOException("Invalid source collection");
                if(old!=null&&(!expected.contains(name)||!old.getName().equals(name)||!old.isDirectory()||Files.isSymbolicLink(old.toPath())))
                    throw new IOException("Existing folder conflict: "+name);
                if(old==null&&expected.contains(name))throw new IOException("Previous source disappeared");
                Set<String> fileNames=new HashSet<>();
                for(Map.Entry<String,byte[]> file:files.entrySet()){
                    if(!safe(file.getKey())||!fileNames.add(fold(file.getKey()))||file.getValue().length>MAX_FILE
                        ||(total=Math.addExact(total,file.getValue().length))>MAX_TOTAL)throw new IOException("Invalid source files");
                }
                File stage=Files.createTempDirectory(root.toPath(),".install-").toFile();
                Swap swap=new Swap(new File(root,name),stage);swaps.add(swap);
                for(Map.Entry<String,byte[]> file:files.entrySet())writeVerified(new File(stage,file.getKey()),file.getValue());
            }
            for(Swap s:swaps){
                if(Files.exists(s.dest.toPath(),LinkOption.NOFOLLOW_LINKS)){
                    File backup=new File(root,".previous-"+UUID.randomUUID());
                    move(s.dest,backup);s.backup=backup;
                }
                move(s.stage,s.dest);s.installed=true;
            }
        } catch(Exception failure){
            Collections.reverse(swaps);
            IOException rollback=null;
            for(Swap s:swaps){
                try{
                    if(s.installed)removeTree(s.dest);
                    if(s.backup!=null)move(s.backup,s.dest);
                    removeTree(s.stage);
                }catch(IOException e){rollback=e;/* preserve hidden recovery files */}
            }
            if(rollback!=null)throw new IOException("Install rollback requires recovery; previous sources retained",rollback);
            throw new IOException(failure.getMessage(),failure);
        }
        for(Swap s:swaps)if(s.backup!=null){try{removeTree(s.backup);}catch(IOException ignored){/* committed; hidden recovery copy */}}
    }
}
