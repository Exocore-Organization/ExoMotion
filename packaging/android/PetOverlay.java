package com.exomotion;

import android.app.Service;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowManager;
import java.io.File;

/** User-enabled, small app overlay. No accessibility access, other-app content,
 * screenshots, keyboard focus, network requests, or editable project data. */
final class PetOverlay {
    private final Service service;
    private final WindowManager manager;
    private final File enabled;
    private FoxView view;
    private WindowManager.LayoutParams params;
    PetOverlay(Service service) {
        this.service=service;
        manager=service.getSystemService(WindowManager.class);
        enabled=new File(service.getFilesDir(),"exo-fox-overlay-enabled");
    }
    private int dp(float n) { return Math.round(n*service.getResources().getDisplayMetrics().density); }
    void show() {
        if (view!=null || !enabled.isFile() || !Settings.canDrawOverlays(service) || manager==null) return;
        try {
            params=new WindowManager.LayoutParams(dp(158),dp(128),
                    WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE|WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL,
                    android.graphics.PixelFormat.TRANSLUCENT);
            params.gravity=Gravity.TOP|Gravity.START;
            int maxX=Math.max(0,service.getResources().getDisplayMetrics().widthPixels-params.width);
            int maxY=Math.max(0,service.getResources().getDisplayMetrics().heightPixels-params.height);
            android.content.SharedPreferences pos=service.getSharedPreferences("exo-fox-position",0);
            params.x=Math.round(maxX*Math.max(0f,Math.min(1f,pos.getFloat("x",1f))));
            params.y=Math.round(maxY*Math.max(0f,Math.min(1f,pos.getFloat("y",maxY==0?0f:(float)dp(104)/maxY))));
            view=new FoxView();
            manager.addView(view,params);
        } catch(RuntimeException e) { hide(); }
    }
    void hide() {
        FoxView old=view; view=null;
        if(old!=null && manager!=null) {
            try { manager.removeViewImmediate(old); } catch(RuntimeException ignored){}
            old.recycle();
        }
    }
    private final class FoxView extends View {
        private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        private static final int SPRITE_SIDE=144;
        private Bitmap sprite=Bitmap.createBitmap(SPRITE_SIDE,SPRITE_SIDE,Bitmap.Config.ARGB_8888);
        private long nextState=0,epoch=SystemClock.elapsedRealtime();
        private String phase="sleeping"; private int frame=-1;
        private float startX,startY;private int baseX,baseY;private boolean dragged;
        FoxView(){super(service);setContentDescription("ExoMotion floating fox. Drag to move. Tap close to disable.");}
        void recycle(){if(sprite!=null){sprite.recycle();sprite=null;}}
        private String label(){
            switch(phase){
                case "thinking":return "Thinking…";case "idea":return "Agent has an idea";
                case "coding":return "Working on code";case "editing":return "Editing…";
                case "rendering":return "Rendering or checking…";case "done":return "Agent reports finished";
                case "error":return "A step needs attention";default:return "Taking a nap…";
            }
        }
        @Override protected void onDraw(Canvas canvas){
            super.onDraw(canvas);
            if(!enabled.isFile()||!Settings.canDrawOverlays(service)){post(()->hide());return;}
            long now=SystemClock.elapsedRealtime();
            if(now>=nextState){
                nextState=now+350;
                String next=EditorActivity.petPhase();
                if(next!=null&&!next.equals(phase)){phase=next;frame=-1;}
            }
            int nextFrame=(int)((now-epoch)/83%1200);
            if(sprite!=null && nextFrame!=frame){
                int[] pixels=EditorActivity.petPixels(phase,nextFrame);
                if(pixels!=null&&pixels.length==SPRITE_SIDE*SPRITE_SIDE)sprite.setPixels(pixels,0,SPRITE_SIDE,0,0,SPRITE_SIDE,SPRITE_SIDE);
                frame=nextFrame;
            }
            float w=getWidth(),h=getHeight(),sz=dp(84);
            paint.setColor(Color.argb(240,17,32,24));
            canvas.drawRoundRect(new RectF(0,dp(72),w,h),dp(13),dp(13),paint);
            float bob=phase.equals("sleeping")?0:(float)Math.sin((now-epoch)/400.0)*dp(2);
            paint.setColor(Color.WHITE);paint.setFilterBitmap(false);
            if(sprite!=null)canvas.drawBitmap(sprite,null,new RectF((w-sz)/2,bob,(w+sz)/2,sz+bob),paint);
            paint.setColor(Color.rgb(163,218,95));paint.setTextSize(dp(10));paint.setTextAlign(Paint.Align.CENTER);
            canvas.drawText("EXOMOTION FOX",w/2,dp(92),paint);
            paint.setColor(Color.rgb(240,247,230));paint.setTextSize(dp(11));
            canvas.drawText(label(),w/2,dp(108),paint);
            paint.setColor(Color.argb(230,27,43,34));canvas.drawCircle(w-dp(12),dp(12),dp(10),paint);
            paint.setColor(Color.WHITE);paint.setTextSize(dp(15));canvas.drawText("×",w-dp(12),dp(17),paint);
            // Slow idle rendering uses less power; visible motion is display-paced.
            postInvalidateDelayed(phase.equals("sleeping")?250:33);
        }
        @Override public boolean onTouchEvent(MotionEvent e){
            if(e.getAction()==MotionEvent.ACTION_DOWN){
                if(e.getX()>getWidth()-dp(28)&&e.getY()<dp(28)){enabled.delete();post(()->hide());return true;}
                startX=e.getRawX();startY=e.getRawY();baseX=params.x;baseY=params.y;dragged=false;return true;
            }
            if(e.getAction()==MotionEvent.ACTION_MOVE){
                float dx=e.getRawX()-startX,dy=e.getRawY()-startY;
                if(Math.abs(dx)>dp(4)||Math.abs(dy)>dp(4))dragged=true;
                if(dragged && view==this){
                    params.x=Math.max(0,Math.min(service.getResources().getDisplayMetrics().widthPixels-params.width,baseX+(int)dx));
                    params.y=Math.max(0,Math.min(service.getResources().getDisplayMetrics().heightPixels-params.height,baseY+(int)dy));
                    try{manager.updateViewLayout(this,params);}catch(RuntimeException ignored){}
                }
                return true;
            }
            if(e.getAction()==MotionEvent.ACTION_UP && dragged && view==this){
                int maxX=Math.max(1,service.getResources().getDisplayMetrics().widthPixels-params.width);
                int maxY=Math.max(1,service.getResources().getDisplayMetrics().heightPixels-params.height);
                service.getSharedPreferences("exo-fox-position",0).edit()
                    .putFloat("x",Math.max(0f,Math.min(1f,(float)params.x/maxX)))
                    .putFloat("y",Math.max(0f,Math.min(1f,(float)params.y/maxY))).apply();
            }
            return true;
        }
    }
}
