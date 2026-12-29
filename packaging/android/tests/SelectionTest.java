package com.exomotion;

/** Picker budget checks on the host JVM. No Android framework calls. */
public final class SelectionTest {
    public static void main(String[] args) {
        long media = 20L << 20;
        for (long limit : new long[]{media, 12L << 20, 64L << 20}) {
            for (long selected : new long[]{limit - 1, limit}) {
                if (EditorActivity.PickerBudget.selectionError("media", selected, limit, limit, true) != null)
                    throw new AssertionError("Valid selection rejected");
            }
            String error = EditorActivity.PickerBudget.selectionError("media", limit+1, limit, limit+1, true);
            if (!error.contains(Long.toString(limit+1)) || !error.contains(Long.toString(limit))
                    || !error.contains("Import model")) throw new AssertionError(error);
        }
        if (EditorActivity.PickerBudget.selectionError("model", media+1, Long.MAX_VALUE, 2*media, true) != null)
            throw new AssertionError("Model routed through the media budget");
        String full = EditorActivity.PickerBudget.selectionError("model", media+1, Long.MAX_VALUE, media, false);
        if (!full.contains("temporary storage") || !full.contains("at least 20971521"))
            throw new AssertionError(full);
    }
}
