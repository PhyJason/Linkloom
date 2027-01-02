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
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Only the newest authorized frame is retained. Waiting and decoding never block the UI. */
final class DesktopSurface extends View {
    interface Output {
        void point(int x,int y);
        void click(int x,int y,String button);
        void button(String which,boolean down);
        void wheel(int delta);
        void rate(String status);
        void lost();
    }
    private final Output output;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService decoder=Executors.newSingleThreadExecutor();
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
    private final RectF image=new RectF();
    private final RemoteViewport viewport=new RemoteViewport();
    private final float density;
    private final int slop;
    private Bitmap frame;
    private byte[] displayedJpeg;
    private long sid,id,ticket,lastFrame,nextDecode;
    private int cursorX,cursorY;
    private boolean closed,reading,pixelMode;
    private final RemoteFrameMeter meter=new RemoteFrameMeter();
    private RemoteFrameMeter.Sample sample;
    private final Runnable receive=this::read;
    private final Runnable expire=()->expired();

    DesktopSurface(Context context,Output output){
        super(context);
        this.output=output;
        density=getResources().getDisplayMetrics().density;
        slop=ViewConfiguration.get(context).getScaledTouchSlop();
        setBackgroundColor(0xff0a1f26);
        setContentDescription("远程画面。轻点选择，长按拖动，双指捏合缩放。");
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
        return id!=0&&frame!=null&&displayedJpeg!=null&&SystemClock.elapsedRealtime()-lastFrame<5000;
    }
    void stop(){
        resetTouch();
        long previous=ticket;
        ticket=0;sid=0;id=0;lastFrame=0;nextDecode=0;pixelMode=false;meter.reset();sample=null;
        main.removeCallbacks(receive);main.removeCallbacks(expire);
        BridgeService.endFrameWait(previous);
        // Never recycle an already displayed bitmap: RenderThread may still reference it.
        frame=null;displayedJpeg=null;viewport.fit(0,0,0,0);image.setEmpty();invalidate();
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
                // Native cursor heartbeats contain only the four coordinate
                // bytes. Only a successfully decoded image may be reused.
                boolean pulse=bytes!=null&&bytes.length==4;
                identical=pulse?previous!=null:sameJpeg(bytes,previous);
                if(!pulse&&!identical)bitmap=decode(bytes);
            } catch(RuntimeException|LinkageError|OutOfMemoryError ignored){ /* lack of fresh frames ends control */ }
            final Bitmap decoded=bitmap;
            final byte[] payload=bytes;
            final long next=gotAt+67; // keep at most one newest-frame decode in flight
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
                if(!valid){
                    if(payload!=null&&payload.length>4){
                        resetTouch();displayedJpeg=null;meter.reset();sample=null;
                        output.rate("等待有效画面");
                    }
                    return;
                }
                boolean changed=!reuse&&(frame==null||frame.getWidth()!=decoded.getWidth()||frame.getHeight()!=decoded.getHeight());
                boolean draw=!reuse||cursorX!=x||cursorY!=y;
                if(changed){resetTouch();meter.reset();sample=null;}
                if(!reuse){frame=decoded;displayedJpeg=payload;}
                cursorX=x;cursorY=y;lastFrame=SystemClock.elapsedRealtime();
                RemoteFrameMeter.Sample observed=meter.observe(lastFrame,reuse?0:payload.length-4);
                if(changed)output.rate("画面已连接");
                if(observed!=null){
                    sample=observed;
                    output.rate(sample.fps==0?"画面无变化":String.format(Locale.ROOT,"%.1f fps · 解码更新",sample.fps));
                }
                main.removeCallbacks(expire);main.postDelayed(expire,5000);
                if(changed){fit();requestLayout();}
                if(draw)postInvalidateOnAnimation();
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
        viewport.fit(getWidth(),getHeight(),frame==null?0:frame.getWidth(),frame==null?0:frame.getHeight());
        if(pixelMode)viewport.nativePixels();
        imageBounds();
    }
    private void imageBounds(){
        image.set(viewport.left,viewport.top,viewport.left+viewport.width,viewport.top+viewport.height);
    }
    void resetZoom(){
        resetTouch();pixelMode=false;viewport.reset();imageBounds();invalidate();
    }
    void showNativePixels(){
        resetTouch();pixelMode=true;viewport.nativePixels();imageBounds();invalidate();
    }
    String metricsText(){
        if(frame==null||displayedJpeg==null)return "等待有效画面";
        return frame.getWidth()+"×"+frame.getHeight()+" · "+(sample==null?"JPEG 采样中":
                String.format(Locale.ROOT,"%.1f KiB/s JPEG",sample.kib)
                +(sample.gap95<0?"":" · 解码间隔 P95 "+sample.gap95+" ms"));
    }
    private boolean snapshot;
    boolean mouseMode(){return mouseMode;}
    void setSnapshot(boolean value){
        if(snapshot==value)return;
        resetTouch();snapshot=value;invalidate();
        setContentDescription(snapshot?"截图模式：轻点发送点击，拖动不控制鼠标。":"远程桌面流式传输。");
    }
    void setMouseMode(boolean mouse){
        resetTouch();mouseMode=mouse;
        setContentDescription(mouse
                ?"远程鼠标模式。滑动移动指针，双指轻点右键。"
                :"远程触屏模式。点哪里就点电脑的哪里，双指捏合缩放。");
    }
    @Override protected void onDraw(Canvas c){
        super.onDraw(c);
        paint.setStyle(Paint.Style.FILL);
        if(frame==null||image.isEmpty()){
            paint.setTextSize(14*density);paint.setTextAlign(Paint.Align.CENTER);paint.setColor(0xffceeae4);
            c.drawText("等待远程画面…",getWidth()/2f,getHeight()/2f,paint);return;
        }
        c.drawBitmap(frame,null,image,paint);
        if(snapshot)return;
        boolean localPointer=mouseMode&&touching&&!two;
        float px=image.left+image.width()*(localPointer?mouseX:cursorX/65535f);
        float py=image.top+image.height()*(localPointer?mouseY:cursorY/65535f);
        paint.setColor(0xff13272d);c.drawCircle(px,py,6*density,paint);
        paint.setColor(Color.WHITE);c.drawCircle(px,py,5*density,paint);
        paint.setColor(0xff008271);c.drawCircle(px,py,3*density,paint);
        if(touching&&!two&&!mouseMode){
            paint.setStyle(Paint.Style.STROKE);paint.setStrokeWidth(density*2);
            paint.setColor(0xc74bf5d7);c.drawCircle(x,y,density*16,paint);
        }
    }
    private static final int WAIT=0, PAN=1, SCROLL=2;
    private boolean touching,moved,two,drag,twoTap,mouseMode;
    private int twoAction;
    private float x,y,startX,startY,wheel,mouseX,mouseY,midX,midY,span,firstX,firstY,firstSpan;
    private boolean scrolled;
    private long sentAt,twoAt;
    private final Runnable hold=this::startDrag;
    private void startDrag(){
        if(snapshot||!touching||moved||two||!online()||!hasWindowFocus())return;
        sendPoint(true);drag=true;output.button("left",true);
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);invalidate();
    }
    private void sendPoint(boolean force){
        long now=SystemClock.uptimeMillis();
        if(!online()||image.isEmpty()||!force&&now-sentAt<23)return;
        sentAt=now;
        output.point(mouseMode?RemoteViewport.normal(mouseX):viewport.pointX(x),
                mouseMode?RemoteViewport.normal(mouseY):viewport.pointY(y));
    }
    void resetTouch(){
        removeCallbacks(hold);
        if(drag)output.button("left",false);
        touching=moved=drag=two=twoTap=scrolled=false;wheel=0;twoAction=WAIT;
        if(getParent()!=null)getParent().requestDisallowInterceptTouchEvent(false);
        invalidate();
    }
    @Override public boolean performClick(){
        super.performClick();
        if(touching&&online()&&hasWindowFocus()){
            if(snapshot)output.click(viewport.pointX(x),viewport.pointY(y),"left");
            else{sendPoint(true);output.button("left",true);output.button("left",false);}
        }
        return true;
    }
    @Override public boolean onTouchEvent(MotionEvent e){
        if(!online()||!hasWindowFocus()){resetTouch();return false;}
        int action=e.getActionMasked();
        if(action==MotionEvent.ACTION_DOWN){
            resetTouch();
            if((snapshot||!mouseMode)&&!viewport.contains(e.getX(),e.getY()))return false;
            if(viewport.empty()||getParent()==null)return false;
            getParent().requestDisallowInterceptTouchEvent(true);
            x=startX=e.getX();y=startY=e.getY();touching=true;
            mouseX=cursorX/65535f;mouseY=cursorY/65535f;
            if(!snapshot)postDelayed(hold,ViewConfiguration.getLongPressTimeout());
        }else if(!touching)return true;
        else if(action==MotionEvent.ACTION_POINTER_DOWN){
            if(e.getPointerCount()!=2){resetTouch();return true;}
            removeCallbacks(hold);
            twoTap=!moved&&!drag;twoAt=SystemClock.uptimeMillis();
            if(drag)output.button("left",false);
            drag=false;two=true;
            midX=firstX=(e.getX(0)+e.getX(1))/2f;midY=firstY=(e.getY(0)+e.getY(1))/2f;
            span=firstSpan=distance(e);
        }else if(action==MotionEvent.ACTION_MOVE&&two&&e.getPointerCount()==2){
            float cx=(e.getX(0)+e.getX(1))/2f,cy=(e.getY(0)+e.getY(1))/2f;
            float width=distance(e);
            if(twoAction==WAIT){
                if(Math.abs(width-firstSpan)>Math.max(6*density,firstSpan*.065f))twoAction=PAN;
                else if(Math.hypot(cx-firstX,cy-firstY)>slop)twoAction=snapshot||viewport.zoomed()?PAN:SCROLL;
                if(twoAction==WAIT)return true;
            }
            if(twoAction==SCROLL&&!scrolled&&Math.abs(width-firstSpan)>Math.max(6*density,firstSpan*.065f))
                twoAction=PAN;
            if(twoAction==PAN){
                viewport.transform(midX,midY,cx,cy,span>1f?width/span:1f);imageBounds();
            }else{
                wheel+=(cy-midY)/(22*density);
                int steps=Math.max(-8,Math.min(8,(int)wheel));
                if(steps!=0){
                    if(!scrolled&&!mouseMode&&viewport.contains(cx,cy))
                        output.point(viewport.pointX(cx),viewport.pointY(cy));
                    scrolled=true;output.wheel(120*steps);wheel-=steps;
                }
            }
            midX=cx;midY=cy;span=width;
        }else if(!two&&(action==MotionEvent.ACTION_MOVE||action==MotionEvent.ACTION_UP)){
            if(drag||moved||Math.hypot(e.getX()-startX,e.getY()-startY)>slop){
                removeCallbacks(hold);moved=true;
                if(mouseMode){
                    mouseX=Math.max(0f,Math.min(1f,mouseX+(e.getX()-x)/image.width()));
                    mouseY=Math.max(0f,Math.min(1f,mouseY+(e.getY()-y)/image.height()));
                }
                x=e.getX();y=e.getY();
                if(!snapshot)sendPoint(action==MotionEvent.ACTION_UP);
            }
            if(action==MotionEvent.ACTION_UP){
                if(!drag&&!moved&&(!snapshot||viewport.contains(e.getX(),e.getY()))){
                    x=e.getX();y=e.getY();performClick();
                }
                resetTouch();
            }
        }else if(action==MotionEvent.ACTION_POINTER_UP||action==MotionEvent.ACTION_CANCEL||action==MotionEvent.ACTION_UP){
            if(action==MotionEvent.ACTION_POINTER_UP&&two&&twoTap&&twoAction==WAIT&&(snapshot||mouseMode)
                    &&SystemClock.uptimeMillis()-twoAt<=250){
                if(snapshot)output.click(viewport.pointX(x),viewport.pointY(y),"right");
                else{sendPoint(true);output.button("right",true);output.button("right",false);}
            }
            resetTouch();
        }
        postInvalidateOnAnimation();return true;
    }
    private static float distance(MotionEvent e){
        return (float)Math.hypot(e.getX(0)-e.getX(1),e.getY(0)-e.getY(1));
    }
}
