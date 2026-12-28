package app.linkloom;

/** The relative touchpad recognizer. The view supplies pointer IDs, pixels and uptime. */
final class TouchpadGestures {
    enum Button {
        LEFT("left"), MIDDLE("middle"), RIGHT("right");

        final String wire;
        Button(String wire){this.wire=wire;}
    }
    interface Output {
        void move(int dx,int dy);
        void wheel(int delta,boolean horizontal);
        void button(Button button,boolean down);
    }

    private final Output out;
    private final float slop2, doubleSlop2, gain, scrollStep;
    private final int tapTimeout, doubleTapTimeout;
    private final Finger[] pointers={new Finger(),new Finger(),new Finger()};

    private int count, peak;
    private long started, lastTap=-1;
    private boolean mayTap, moved, second, dragging, lifting, blocked;
    private float lastTapX,lastTapY,lastX,lastY,moveX,moveY,scroll;
    private int axis; // 0: not committed, 1: horizontal, 2: vertical
    private Button held;

    TouchpadGestures(Output out,float slop,float doubleSlop,float gain,float scrollStep,
                     int tapTimeout,int doubleTapTimeout){
        this.out=out;this.slop2=slop*slop;this.doubleSlop2=doubleSlop*doubleSlop;
        this.gain=gain;this.scrollStep=scrollStep;
        this.tapTimeout=tapTimeout;this.doubleTapTimeout=doubleTapTimeout;
    }

    private static final class Finger {
        int id=-1;
        float ox,oy,x,y;
        void start(int id,float x,float y){this.id=id;ox=this.x=x;oy=this.y=y;}
    }

    private Finger find(int id){
        for(Finger f:pointers)if(f.id==id)return f;
        return null;
    }
    private static float distance2(float dx,float dy){return dx*dx+dy*dy;}

    void down(int id,float x,float y,long now){
        if(find(id)!=null)return;
        if(count==0){
            started=now;
            second=held==null&&lastTap>=0&&now>=lastTap&&now-lastTap<=doubleTapTimeout
                    &&distance2(x-lastTapX,y-lastTapY)<=doubleSlop2;
            lastTap=-1;
            mayTap=held==null;
            lastX=x;lastY=y;
        }else{
            // Another finger cancels a pending double-tap, not the first click already sent.
            flushMoves();
            moveX=moveY=0;
            if(moved)mayTap=false;
            second=false;
            if(dragging){
                endDrag();
                blocked=true;
            }
            if(lifting||held!=null)blocked=true;
        }
        for(Finger f:pointers)if(f.id==-1){f.start(id,x,y);break;}
        count++;
        peak=Math.max(peak,count);
        if(count==2&&!blocked){
            lastX=(pointers[0].x+pointers[1].x)*.5f;
            lastY=(pointers[0].y+pointers[1].y)*.5f;
        }else if(count>=3){
            if(axis!=0)mayTap=false;
            if(count>3)blocked=true;
        }
    }

    void position(int id,float x,float y){
        Finger f=find(id);
        if(f==null)return;
        f.x=x;f.y=y;
        if(distance2(x-f.ox,y-f.oy)>slop2)mayTap=false;
    }

    void motion(){
        if(blocked||lifting||count==0)return;
        if(count==1){
            Finger f=pointers[0];
            if(!moved){
                if(distance2(f.x-f.ox,f.y-f.oy)<=slop2)return;
                mayTap=false;moved=true;
                if(second&&held==null){
                    dragging=true;
                    out.button(Button.LEFT,true);
                }
            }
            moveX=bounded(moveX+(f.x-lastX)*gain);
            moveY=bounded(moveY+(f.y-lastY)*gain);
            lastX=f.x;lastY=f.y;
        }else if(count==2){
            Finger a=pointers[0],b=pointers[1];
            float x=(a.x+b.x)*.5f, y=(a.y+b.y)*.5f;
            float dx=x-lastX,dy=y-lastY;
            if(axis==0){
                if(distance2(dx,dy)<=slop2)return;
                mayTap=false;
                axis=Math.abs(dx)>Math.abs(dy)?1:2;
            }
            // Natural scrolling: the content follows the fingers. Windows' vertical
            // and horizontal wheel messages have opposite signs for this convention.
            scroll+=(axis==1?-dx:dy)/scrollStep;
            lastX=x;lastY=y;
            int steps=Math.max(-10,Math.min(10,(int)scroll));
            if(steps!=0){
                scroll-=steps;
                out.wheel(120*steps,axis==1);
            }
        }
    }

    void up(int id,long now){
        Finger f=find(id);
        if(count==0 || f==null&&!blocked)return;
        if(f!=null)f.id=-1;
        if(--count>0){
            // The trailing finger of a chord must not start moving or clicking.
            lifting=true;
            return;
        }
        flushMoves();
        endDrag();
        if(!blocked&&mayTap&&held==null&&now>=started&&now-started<=tapTimeout){
            if(peak==1&&!second&&f!=null){
                lastTap=now;lastTapX=f.x;lastTapY=f.y;
            }
            pulse(peak==1?Button.LEFT:peak==2?Button.RIGHT:Button.MIDDLE);
        }
        clearFingers();
    }

    private static float bounded(float value){return Math.max(-4096,Math.min(4096,value));}
    boolean pendingMove(){return Math.abs(moveX)>=1||Math.abs(moveY)>=1;}

    void flushMoves(){
        int dx=(int)moveX,dy=(int)moveY;
        moveX-=dx;moveY-=dy;
        if(dx!=0||dy!=0)out.move(dx,dy);
    }

    boolean press(Button button){
        if(held!=null||dragging)return false;
        flushMoves();
        lastTap=-1;second=false;mayTap=false;
        if(count>1)blocked=true;
        held=button;
        out.button(held,true);
        return true;
    }

    void release(Button button){
        if(held!=button)return;
        flushMoves();
        out.button(held,false);
        held=null;
    }

    void click(Button button){
        if(held!=null||dragging)return;
        flushMoves();
        lastTap=-1;second=false;mayTap=false;
        pulse(button);
    }

    private void pulse(Button button){
        out.button(button,true);
        out.button(button,false);
    }

    private void endDrag(){
        if(dragging){
            flushMoves();
            out.button(Button.LEFT,false);
            dragging=false;
        }
    }

    void cancel(){
        cancelTouch();
        if(held!=null)release(held);
    }

    void cancelTouch(){
        // Discard untransmitted movement; never discard a required mouse-up.
        moveX=moveY=0;
        endDrag();
        lastTap=-1;
        clearFingers();
    }

    private void clearFingers(){
        for(Finger f:pointers)f.id=-1;
        count=peak=axis=0;
        moveX=moveY=scroll=0;
        mayTap=moved=second=lifting=blocked=false;
    }

    boolean dragging(){return dragging;}
    boolean scrolling(){return axis!=0&&!lifting&&!blocked;}
}
