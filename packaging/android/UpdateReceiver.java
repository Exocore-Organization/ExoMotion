package com.exomotion;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Receives only our explicit installer callback and the system package-replaced event. */
public final class UpdateReceiver extends BroadcastReceiver {
    @Override public void onReceive(Context context, Intent intent) {
        if (Intent.ACTION_MY_PACKAGE_REPLACED.equals(intent.getAction())) ApkUpdater.replaced(context);
        else if (ApkUpdater.RESULT.equals(intent.getAction())) ApkUpdater.result(context, intent);
    }
}
