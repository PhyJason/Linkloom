package app.linkloom;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;

/** Android pointer routing and frame batching for the relative touchpad. */
final class Trackpad extends View {
    private final TouchpadGestures gestures;
    private final float density;
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
    private float[] grid=new float[0];
    private int accent=0xff007c6e;
    private boolean touching, tracking, frameQueued;
    private float x,y;
    private final Runnable frame=this::flushFrame;

    Trackpad(Context context,TouchpadGestures.Output output){
        super(context);
        density=getResources().getDisplayMetrics().density;
        ViewConfiguration config=ViewConfiguration.get(context);
        gestures=new TouchpadGestures(output,config.getScaledTouchSlop(),
                Math.min(config.getScaledDoubleTapSlop(),28*density),
                2.6f/density,18*density,220,ViewConfiguration.getDoubleTapTimeout());
        setContentDescription("触控板。单指轻点左键，连续轻点双击，第二下按住拖动。双指轻点右键或滑动滚动，三指轻点中键。");
        setClickable(true);
        setFocusable(true);
    }

    void setAccent(int color){accent=color;invalidate();}

    void reset(){
        clearFrame();
        gestures.cancel();
        touching=tracking=false;
        invalidate();
    }

    boolean press(TouchpadGestures.Button button){return gestures.press(button);}
    void release(TouchpadGestures.Button button){gestures.release(button);}
    void click(TouchpadGestures.Button button){gestures.click(button);}

    @Override public boolean performClick(){
        super.performClick();
        click(TouchpadGestures.Button.LEFT);
        return true;
    }

    @Override public boolean onTouchEvent(MotionEvent e){
        int action=e.getActionMasked(),i=e.getActionIndex();
        if(action==MotionEvent.ACTION_DOWN){
            tracking=true;
            gestures.down(e.getPointerId(0),e.getX(),e.getY(),e.getEventTime());
        }else if(!tracking){
            return true;
        }else if(action==MotionEvent.ACTION_POINTER_DOWN){
            positions(e,-1);
            gestures.down(e.getPointerId(i),e.getX(i),e.getY(i),e.getEventTime());
        }else if(action==MotionEvent.ACTION_MOVE){
            // A coalesced move can include crossing the tap threshold even if it ends near the origin.
            for(int h=0;h<e.getHistorySize();h++){positions(e,h);gestures.motion();}
            positions(e,-1);gestures.motion();
            if(gestures.pendingMove()&&!frameQueued){frameQueued=true;postOnAnimation(frame);}
        }else if(action==MotionEvent.ACTION_POINTER_UP||action==MotionEvent.ACTION_UP){
            positions(e,-1);gestures.motion();
            gestures.up(e.getPointerId(i),e.getEventTime());
            if(action==MotionEvent.ACTION_UP){clearFrame();tracking=false;}
        }else if(action==MotionEvent.ACTION_CANCEL){
            clearFrame();gestures.cancelTouch();tracking=false;
        }
        touching=tracking&&e.getPointerCount()==1;
        if(touching){x=e.getX();y=e.getY();}
        postInvalidateOnAnimation();
        return true;
    }

    private void positions(MotionEvent e,int history){
        for(int p=0;p<e.getPointerCount();p++){
            gestures.position(e.getPointerId(p),history<0?e.getX(p):e.getHistoricalX(p,history),
                    history<0?e.getY(p):e.getHistoricalY(p,history));
        }
    }

    private void flushFrame(){frameQueued=false;gestures.flushMoves();}
    private void clearFrame(){removeCallbacks(frame);frameQueued=false;}

    @Override protected void onSizeChanged(int w,int h,int ow,int oh){
        super.onSizeChanged(w,h,ow,oh);
        float step=16*density, margin=13*density;
        int cols=Math.max(0,(int)((w-2*margin)/step)+1);
        int rows=Math.max(0,(int)((h-2*margin)/step)+1);
        grid=new float[cols*rows*2];
        float sx=(w-(cols-1)*step)/2,sy=(h-(rows-1)*step)/2;
        int i=0;
        for(int r=0;r<rows;r++)for(int c=0;c<cols;c++){
            grid[i++]=sx+c*step;grid[i++]=sy+r*step;
        }
    }

    @Override protected void onDraw(Canvas c){
        super.onDraw(c);
        paint.setColor((accent&0xffffff)|0x29000000);
        paint.setStrokeWidth(2*density);
        paint.setStrokeCap(Paint.Cap.ROUND);
        c.drawPoints(grid,paint);
        if(touching&&!gestures.scrolling()){
            paint.setColor((accent&0xffffff)|0x22000000);c.drawCircle(x,y,22*density,paint);
            paint.setColor((accent&0xffffff)|0x88000000);c.drawCircle(x,y,5*density,paint);
        }
        String prompt=gestures.dragging()?"拖动中 · 松开即放下":
                gestures.scrolling()?"双指滚动":!tracking?"以指滑动 · 轻点选择":null;
        if(prompt!=null){
            paint.setTextSize(14*getResources().getDisplayMetrics().scaledDensity);
            paint.setTextAlign(Paint.Align.CENTER);
            paint.setColor(accent);
            c.drawText(prompt,getWidth()/2f,getHeight()/2f-(paint.ascent()+paint.descent())/2,paint);
        }
    }
}
