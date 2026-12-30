package com.exomotion;
import java.io.*;
import java.nio.file.*;
import java.util.*;

/** Runs on the host JVM without Android services. Tests actual stage/rename,
 * readback and fail-closed install behavior against temporary files. */
public final class PrivateEffectStorageTest {
    private interface Action{void run()throws Exception;}
    private static void reject(Action action)throws Exception{
        try{action.run();}catch(IOException expected){return;}
        throw new AssertionError("Expected storage rejection");
    }
    private static void check(boolean condition){if(!condition)throw new AssertionError("Storage invariant");}
    private static Map<String,byte[]> effect(int version){
        Map<String,byte[]> files=new LinkedHashMap<>();
        files.put("effect.json",("{\"versionCode\":"+version+"}").getBytes());
        files.put("shader.wgsl",("shader-"+version).getBytes());
        return files;
    }
    public static void main(String[] args)throws Exception{
        Path temp=Files.createTempDirectory("exomotion-storage-test");
        try{
            File root=PrivateEffectStorage.root(temp.toFile());
            check(root.isDirectory()&&root.toPath().equals(temp.resolve("effects")));
            Map<String,byte[]> original=effect(1);
            File legacy=Files.createDirectory(temp.resolve("legacy-effects")).toFile();
            Files.write(legacy.toPath().resolve("shader.wgsl"),original.get("shader.wgsl"));
            PrivateEffectStorage.install(root,Map.of("smooth",original),Set.of());
            File smooth=new File(root,"smooth");
            check(PrivateEffectStorage.same(original,PrivateEffectStorage.files(smooth)));
            check(PrivateEffectStorage.same(original,PrivateEffectStorage.files(smooth)));
            check(Arrays.equals(Files.readAllBytes(legacy.toPath().resolve("shader.wgsl")),original.get("shader.wgsl")));
            reject(()->PrivateEffectStorage.install(root,Map.of("smooth",effect(2)),Set.of()));
            reject(()->PrivateEffectStorage.install(root,Map.of("SMOOTH",effect(2)),Set.of("SMOOTH")));
            check(PrivateEffectStorage.same(original,PrivateEffectStorage.files(smooth)));
            Map<String,Map<String,byte[]>> bad=new LinkedHashMap<>();
            bad.put("new_effect",effect(1));bad.put("../escape",effect(1));
            reject(()->PrivateEffectStorage.install(root,bad,Set.of()));
            check(!new File(root,"new_effect").exists()&&!temp.resolve("escape").toFile().exists());
            PrivateEffectStorage.install(root,Map.of("smooth",effect(2)),Set.of("smooth"));
            check(PrivateEffectStorage.same(effect(2),PrivateEffectStorage.files(smooth)));
            check(PrivateEffectStorage.root(temp.toFile()).equals(root));
            reject(()->PrivateEffectStorage.install(root,Map.of("absent",effect(1)),Set.of("absent")));
            Path unsafe=temp.resolve("unsafe");Files.createSymbolicLink(unsafe,smooth.toPath());
            reject(()->PrivateEffectStorage.files(unsafe.toFile()));
            check(Arrays.equals(Files.readAllBytes(legacy.toPath().resolve("shader.wgsl")),original.get("shader.wgsl")));
            try(DirectoryStream<Path> paths=Files.newDirectoryStream(root.toPath())){
                for(Path p:paths)check(!p.getFileName().toString().startsWith(".install-")&&!p.getFileName().toString().startsWith(".previous-"));
            }
            System.out.println("Private effects storage: verified migration copy, conflicts, atomic update, rollback and symlink rejection");
        }finally{
            try(java.util.stream.Stream<Path> walk=Files.walk(temp)){
                for(Path p:(Iterable<Path>)walk.sorted(Comparator.reverseOrder())::iterator)Files.deleteIfExists(p);
            }
        }
    }
}
