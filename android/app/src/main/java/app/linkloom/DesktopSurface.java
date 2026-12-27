package app.linkloom;

import android.content.Context;
import android.graphics.*;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Only the newest authorized frame is retained. Waiting and decoding never block the UI. */
final class DesktopSurface extends View {
    interface Output {
        void point(int x,int y);
        void left(boolean down);
        void wheel(int delta);
        void lost();
    }
    private final Output output;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService decoder=Executors.newSingleThreadExecutor();
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
    private final RectF image=new RectF();
    private final float density;
    private final int slop;
    private Bitmap frame;
    private byte[] displayedJpeg;
    private long sid,id,ticket,lastFrame,nextDecode;
    private int cursorX,cursorY;
    private boolean closed,reading;
    private final Runnable receive=this::read;
    private final Runnable expire=()->expired();

    DesktopSurface(Context context,Output output){
        super(context);
        this.output=output;
        density=getResources().getDisplayMetrics().density;
        slop=ViewConfiguration.get(context).getScaledTouchSlop();
        setBackgroundColor(0xff0a1f26);
        setContentDescription("电脑主屏。轻点选择，滑动定位，长按拖动，双指上下滚动。");
        setClickable(true);setSaveEnabled(false);
    }
    void watch(long session,long request){
        if(closed||session==sid&&request==id)return;
        stop();
        sid=session;id=request;
        ticket=BridgeService.beginFrameWait();
        if(ticket==0){main.post(expire);return;}
        schedule();
        main.postDelayed(expire,8000);
    }
    boolean online(){
        return id!=0&&frame!=null&&SystemClock.elapsedRealtime()-lastFrame<5000;
    }
    void stop(){
        resetTouch();
        long previous=ticket;
        ticket=0;sid=0;id=0;lastFrame=0;nextDecode=0;
        main.removeCallbacks(receive);main.removeCallbacks(expire);
        BridgeService.endFrameWait(previous);
        // Never recycle an already displayed bitmap: RenderThread may still reference it.
        frame=null;displayedJpeg=null;image.setEmpty();invalidate();
    }
    void close(){closed=true;stop();decoder.shutdownNow();}
    private void expired(){
        if(id!=0&&!closed){stop();output.lost();}
    }
    private static Bitmap decode(byte[] data){
        if(data==null||data.length<9||data.length>400*1024+4
                ||(data[4]&255)!=255||(data[5]&255)!=216||(data[6]&255)!=255)return null;
        BitmapFactory.Options opt=new BitmapFactory.Options();
        opt.inJustDecodeBounds=true;
        BitmapFactory.decodeByteArray(data,4,data.length-4,opt);
        if(opt.outHeight<1||opt.outWidth<1||opt.outWidth>1280||opt.outHeight>1280
                ||!"image/jpeg".equals(opt.outMimeType))return null;
        opt.inJustDecodeBounds=false;
        return BitmapFactory.decodeByteArray(data,4,data.length-4,opt);
    }
    static boolean sameJpeg(byte[] incoming,byte[] displayed){
        if(incoming==null||displayed==null||incoming.length!=displayed.length||incoming.length<=4)
            return false;
        // The four byte cursor prefix changes independently of the image.
        // Compare every JPEG byte (no hash collisions or validity shortcut).
        for(int i=4;i<incoming.length;i++)
            if(incoming[i]!=displayed[i])return false;
        return true;
    }
    private void schedule(){
        if(!closed&&ticket!=0&&!reading){
            main.removeCallbacks(receive);
            main.postDelayed(receive,Math.max(0,nextDecode-SystemClock.uptimeMillis()));
        }
    }
    private void read(){
        if(id==0||closed||reading||ticket==0)return;
        final long token=ticket,s=sid,k=id;
        final byte[] previous=displayedJpeg;
        reading=true;
        decoder.execute(()->{
            byte[] bytes=null;
            Bitmap bitmap=null;
            boolean identical=false;
            long gotAt=0;
            try {
                bytes=BridgeService.awaitFrame(s,k,token);
                gotAt=SystemClock.uptimeMillis();
                identical=sameJpeg(bytes,previous);
                if(!identical)bitmap=decode(bytes);
            } catch(RuntimeException|LinkageError|OutOfMemoryError ignored){ /* lack of fresh frames ends control */ }
            final Bitmap decoded=bitmap;
            final byte[] payload=bytes;
            final long next=gotAt+130; // retain the original rate cap under bursts
            final boolean reuse=identical;
            final boolean valid=reuse||decoded!=null;
            final int x=valid?((payload[0]&255)<<8)|(payload[1]&255):0;
            final int y=valid?((payload[2]&255)<<8)|(payload[3]&255):0;
            main.post(()->{
                reading=false;
                if(closed||id==0||token!=ticket){
                    if(decoded!=null)decoded.recycle();
                    schedule();
                    return;
                }
                // A null frame means stop/timeout. Do not start a retry poll;
                // the existing UI watchdog still expires the view.
                if(payload!=null){nextDecode=next;schedule();}
                if(!valid)return;
                boolean changed=!reuse&&(frame==null||frame.getWidth()!=decoded.getWidth()||frame.getHeight()!=decoded.getHeight());
                boolean draw=!reuse||cursorX!=x||cursorY!=y;
                if(changed)resetTouch();
                if(!reuse){frame=decoded;displayedJpeg=payload;}
                cursorX=x;cursorY=y;lastFrame=SystemClock.elapsedRealtime();
                main.removeCallbacks(expire);main.postDelayed(expire,5000);
                if(changed){fit();requestLayout();}
                if(draw)invalidate();
            });
        });
    }
    @Override protected void onMeasure(int widthSpec,int heightSpec){
        int w=MeasureSpec.getSize(widthSpec);
        float ratio=frame==null?9f/16:frame.getHeight()/(float)frame.getWidth();
        int h=Math.round(Math.max(172*density,Math.min(420*density,w*ratio)));
        setMeasuredDimension(w,resolveSize(h,heightSpec));
    }
    @Override protected void onSizeChanged(int w,int h,int oldW,int oldH){
        resetTouch();fit();
    }
    private void fit(){
        if(frame==null||getWidth()==0||getHeight()==0){image.setEmpty();return;}
        float scale=Math.min(getWidth()/(float)frame.getWidth(),getHeight()/(float)frame.getHeight());
        float dx=(getWidth()-frame.getWidth()*scale)/2,dy=(getHeight()-frame.getHeight()*scale)/2;
        image.set(dx,dy,getWidth()-dx,getHeight()-dy);
    }
    @Override protected void onDraw(Canvas c){
        super.onDraw(c);
        paint.setStyle(Paint.Style.FILL);
        if(frame==null||image.isEmpty()){
            paint.setTextSize(14*density);paint.setTextAlign(Paint.Align.CENTER);paint.setColor(0xffceeae4);
            c.drawText("等待电脑主屏画面…",getWidth()/2f,getHeight()/2f,paint);return;
        }
        c.drawBitmap(frame,null,image,paint);
        float px=image.left+image.width()*cursorX/65535f,py=image.top+image.height()*cursorY/65535f;
        paint.setColor(0xff13272d);c.drawCircle(px,py,6*density,paint);
        paint.setColor(Color.WHITE);c.drawCircle(px,py,5*density,paint);
        paint.setColor(0xff008271);c.drawCircle(px,py,3*density,paint);
        if(touching&&!scroll){
            paint.setStyle(Paint.Style.STROKE);paint.setStrokeWidth(density*2);
            paint.setColor(0xc74bf5d7);c.drawCircle(x,y,density*16,paint);
        }
    }
    private boolean touching,moved,scroll,drag;
    private float x,y,startX,startY,wheel;
    private long sentAt;
    private final Runnable hold=this::startDrag;
    private void startDrag(){
        if(!touching||moved||scroll||!online()||!hasWindowFocus())return;
        sendPoint(true);drag=true;output.left(true);
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);invalidate();
    }
    private static int normal(float v){
        return Math.round(Math.min(1,Math.max(0,v))*65535);
    }
    private void sendPoint(boolean force){
        long now=SystemClock.uptimeMillis();
        if(!online()||image.isEmpty()||!force&&now-sentAt<23)return;
        sentAt=now;
        output.point(normal((x-image.left)/image.width()),normal((y-image.top)/image.height()));
    }
    void resetTouch(){
        removeCallbacks(hold);
        if(drag)output.left(false);
        touching=moved=drag=scroll=false;wheel=0;
        if(getParent()!=null)getParent().requestDisallowInterceptTouchEvent(false);
        invalidate();
    }
    @Override public boolean performClick(){
        super.performClick();
        if(touching&&online()&&hasWindowFocus()){output.left(true);output.left(false);}
        return true;
    }
    @Override public boolean onTouchEvent(MotionEvent e){
        if(!online()||!hasWindowFocus()){resetTouch();return false;}
        int action=e.getActionMasked();
        if(action==MotionEvent.ACTION_DOWN){
            resetTouch();
            if(!image.contains(e.getX(),e.getY()))return false;
            getParent().requestDisallowInterceptTouchEvent(true);
            x=startX=e.getX();y=startY=e.getY();touching=true;
            sendPoint(true);postDelayed(hold,ViewConfiguration.getLongPressTimeout());
        }else if(!touching)return true;
        else if(action==MotionEvent.ACTION_POINTER_DOWN){
            removeCallbacks(hold);
            if(drag)output.left(false);
            drag=false;scroll=true;y=(e.getY(0)+e.getY(1))/2;
        }else if(action==MotionEvent.ACTION_MOVE&&scroll&&e.getPointerCount()>1){
            float next=(e.getY(0)+e.getY(1))/2;
            wheel+=(next-y)/(22*density);y=next;
            int steps=Math.max(-8,Math.min(8,(int)wheel));
            if(steps!=0){output.wheel(120*steps);wheel-=steps;}
        }else if(!scroll&&(action==MotionEvent.ACTION_MOVE||action==MotionEvent.ACTION_UP)){
            if(drag||moved||Math.hypot(e.getX()-startX,e.getY()-startY)>slop){
                removeCallbacks(hold);moved=true;x=e.getX();y=e.getY();
                sendPoint(action==MotionEvent.ACTION_UP);
            }
            if(action==MotionEvent.ACTION_UP){
                if(!drag&&!moved)performClick();
                resetTouch();
            }
        }else if(action==MotionEvent.ACTION_POINTER_UP||action==MotionEvent.ACTION_CANCEL||action==MotionEvent.ACTION_UP){
            resetTouch();
        }
        invalidate();return true;
    }
}
