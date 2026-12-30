package com.exomotion;
/** Host JVM test: only the dedicated shared tree and its two parents are acceptable. */
public final class EffectFilesTest {
  public static void main(String[] args) {
    for(String id : new String[]{"primary:exocore","primary:exocore/ExoMotion","primary:exocore/ExoMotion/effects"})
      if(!EffectFiles.allowedTree(id))throw new AssertionError(id);
    for(String id : new String[]{null,"primary:","primary:Download","primary:Android","primary:exocore/other","primary:exocore/ExoMotion/effects/sub","secondary:exocore","primary:exocore/../DCIM"})
      if(EffectFiles.allowedTree(id))throw new AssertionError("Unexpected grant: "+id);
    System.out.println("Dedicated effects-tree grant policy passed");
  }
}
