package app.linkloom;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;

/** A relative pointer surface. Only gestures inside this foreground view become events. */
final class Trackpad extends View {
    interface Output {
        void move(int dx,int dy);
        void wheel(int delta);
        void left(boolean down);
    }
    private final Output output;
    private final float density;
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
    private final int slop;
    private int accent=0xff007c6e;
    void setAccent(int color){accent=color;invalidate();}
    private boolean touching, dragging, moved, scrolling;
    private float x, y, originX, originY, dx, dy, scroll;
    private final Runnable hold=() -> beginDrag();

    Trackpad(Context context, Output output) {
        super(context);
        this.output=output;
        density=getResources().getDisplayMetrics().density;
        slop=ViewConfiguration.get(context).getScaledTouchSlop();
        setContentDescription("触控板。单指移动，轻点左键，长按拖拽，双指滚动。");
        setClickable(true);
    }

    private void beginDrag(){
        if(!touching || scrolling || moved) return;
        dragging=true;
        performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS);
        output.left(true); invalidate();
    }

    private void flush() {
        removeCallbacks(frame);hasPending=false;
        if(!touching) return;
        int mx=Math.round(dx), my=Math.round(dy);
        dx-=mx; dy-=my;
        if(mx!=0 || my!=0) output.move(mx,my);
    }

    void reset(){
        removeCallbacks(hold);removeCallbacks(frame);hasPending=false;
        if(dragging) output.left(false);
        touching=dragging=moved=scrolling=false;
        dx=dy=scroll=0;
        if(getParent()!=null) getParent().requestDisallowInterceptTouchEvent(false);
        invalidate();
    }

    @Override public boolean performClick(){
        super.performClick();
        output.left(true); output.left(false);
        return true;
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        switch(e.getActionMasked()){
            case MotionEvent.ACTION_DOWN:
                reset();
                getParent().requestDisallowInterceptTouchEvent(true);
                touching=true;
                x=originX=e.getX();y=originY=e.getY();
                postDelayed(hold,ViewConfiguration.getLongPressTimeout());
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                if(!touching) return true;
                removeCallbacks(hold);
                if(dragging) output.left(false);
                dragging=false; scrolling=true; moved=true;
                y=(e.getY(0)+e.getY(1))/2;
                break;
            case MotionEvent.ACTION_MOVE:
                if(!touching) return true;
                if(scrolling) {
                    if(e.getPointerCount()<2) return true;
                    float cy=(e.getY(0)+e.getY(1))/2;
                    scroll+=(cy-y)/(21*density); y=cy;
                    int steps=Math.max(-8,Math.min(8,(int)scroll));
                    if(steps!=0) {output.wheel(120*steps);scroll-=steps;}
                } else {
                    if(!moved && !dragging && Math.hypot(e.getX()-originX,e.getY()-originY)<slop)
                        return true;
                    removeCallbacks(hold); moved=true;
                    dx+=(e.getX()-x)*2.6f/density; dy+=(e.getY()-y)*2.6f/density;
                    x=e.getX(); y=e.getY();
                    if(!hasPending){hasPending=true;postOnAnimation(frame);}
                }
                break;
            case MotionEvent.ACTION_POINTER_UP:
                // Do not turn a completed two-finger scroll into a one-finger click.
                if(scrolling) reset();
                break;
            case MotionEvent.ACTION_UP:
                if(touching){
                    flush();
                    if(!moved && !dragging && !scrolling) performClick();
                }
                reset();
                break;
            case MotionEvent.ACTION_CANCEL:
                reset();
                break;
        }
        invalidate();
        return true;
    }

    private boolean hasPending;
    private final Runnable frame=() -> {hasPending=false;flush();};

    @Override protected void onDraw(Canvas c){
        super.onDraw(c);
        paint.setColor((accent&0xffffff)|0x29000000);
        for(float px=15*density;px<getWidth();px+=16*density)
            for(float py=14*density;py<getHeight();py+=16*density)
                c.drawCircle(px,py,density,paint);
        paint.setTextSize(14*getResources().getDisplayMetrics().scaledDensity);
        paint.setTextAlign(Paint.Align.CENTER);
        paint.setColor(accent);
        c.drawText(dragging?"拖拽中 · 松开即放下":scrolling?"双指滚动":"轻点选择   /   长按拖拽",getWidth()/2f,getHeight()/2f,paint);
        if(touching && !scrolling){
            paint.setColor((accent&0xffffff)|0x22000000);c.drawCircle(x,y,24*density,paint);
            paint.setColor((accent&0xffffff)|0x88000000);c.drawCircle(x,y,6*density,paint);
        }
    }
}
