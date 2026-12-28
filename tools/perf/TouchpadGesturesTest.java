package app.linkloom;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import static app.linkloom.TouchpadGestures.Button.*;

/** Exercises pointer timing, identity and the ordered events sent to the PC. */
final class TouchpadGesturesTest implements TouchpadGestures.Output {
    private final List<String> events=new ArrayList<>();
    private final TouchpadGestures g=new TouchpadGestures(this,8,28,1,18,220,300);

    @Override public void move(int dx,int dy){events.add("move:"+dx+","+dy);}
    @Override public void wheel(int delta,boolean horizontal){events.add((horizontal?"x:":"y:")+delta);}
    @Override public void button(TouchpadGestures.Button b,boolean down){
        events.add(b.wire+(down?"+":"-"));
    }
    private void eq(String name,String... expected){
        if(!events.equals(Arrays.asList(expected)))
            throw new AssertionError(name+": expected "+Arrays.toString(expected)+", got "+events);
        events.clear();
    }
    private void tap(long start,float x){
        g.down(9,x,20,start);g.up(9,start+50);
    }
    private void moveFinger(int id,float x,float y){
        g.position(id,x,y);g.motion();
    }
    private void two(long start){
        g.down(3,10,20,start);g.down(14,38,20,start+17);
    }
    private void shiftTwo(float dx,float dy){
        g.position(14,38+dx,20+dy);g.position(3,10+dx,20+dy);g.motion();
    }

    private void clicksAndDrag(){
        tap(0,20);
        eq("immediate first tap","left+","left-");
        tap(145,23);
        eq("second tap sends a second click","left+","left-");
        g.down(2,20,20,340);moveFinger(2,37,20);g.up(2,400);
        eq("third tap does not re-arm after a pair","move:17,0");

        tap(1000,20);
        g.down(6,22,20,1170);moveFinger(6,30,20);
        eq("tap and second contact within touch slop","left+","left-");
        moveFinger(6,38,32);moveFinger(6,40,34);
        eq("drag initiates before motion reaches the frame","left+");
        g.up(6,1420);
        eq("drag ends after its final move","move:18,14","left-");
        tap(1500,20);
        g.down(1,78,20,1610);moveFinger(1,98,20);g.up(1,1670);
        eq("distant retap never drags","left+","left-","move:20,0");
        tap(2000,20);
        g.down(1,20,20,2400);moveFinger(1,40,20);g.up(1,2480);
        eq("late retap never drags","left+","left-","move:20,0");
        g.down(1,20,20,3000);g.up(1,3240);
        eq("stationary hold isn't a click or drag");
    }

    private void chordAndScroll(){
        two(0);g.up(14,60);eq("right click waits for both releases");
        g.up(3,88);eq("two-finger right click","right+","right-");
        two(250);g.down(7,60,20,275);g.up(3,302);g.up(7,315);g.up(14,330);
        eq("three-finger middle with out-of-order lifting","middle+","middle-");
        two(400);g.up(3,444);moveFinger(14,50,20);g.up(14,470);
        eq("trailing finger movement invalidates the chord");
        two(700);g.up(3,743);g.down(7,15,25,750);g.up(7,760);g.up(14,780);
        eq("adding a finger after first lift cannot click");
        two(1000);shiftTwo(4,20);shiftTwo(60,40);shiftTwo(60,-4);
        g.up(3,1060);moveFinger(14,140,90);g.up(14,1080);
        eq("vertical axis lock, reverse, no motion or click after lifting","y:120","y:120","y:-240");
        two(1200);shiftTwo(40,8);shiftTwo(17,100);g.up(14,1280);g.up(3,1310);
        eq("horizontal direction and axis lock","x:-240","x:120");
        two(1400);shiftTwo(9,1);g.up(14,1440);g.up(3,1450);
        eq("movement below one full wheel tick still suppresses click");
        two(1500);g.down(7,60,20,1515);g.down(2,80,20,1520);
        g.up(3,1550);g.up(14,1560);g.up(7,1562);g.up(2,1565);
        eq("ignore four fingers safely even if most fingers lift first");
        tap(1750,35);eq("next independent touch still works","left+","left-");
    }

    private void heldButtonsAndCancel(){
        g.down(11,10,10,0);moveFinger(11,23,10);
        if(!g.press(LEFT)||g.press(RIGHT))throw new AssertionError("held button ownership");
        g.release(RIGHT);
        moveFinger(11,42,10);
        g.release(LEFT);g.up(11,80);
        eq("hold left on rail while moving on pad","move:13,0","left+","move:19,0","left-");
        g.press(MIDDLE);g.down(11,10,10,100);moveFinger(11,32,10);g.up(11,170);
        g.cancel();
        eq("middle drag and cancellation","middle+","move:22,0","middle-");
        g.press(RIGHT);tap(200,20);g.release(RIGHT);g.cancel();
        eq("rail suppresses extra taps","right+","right-");
        g.click(RIGHT);eq("keyboard/accessibility click","right+","right-");
        tap(400,20);g.down(5,20,20,530);moveFinger(5,45,20);g.cancel();g.up(5,603);
        eq("focus/layout loss ends drag, discards queued motion","left+","left-","left+","left-");
        tap(640,20);g.cancel();g.down(2,20,20,750);moveFinger(2,35,20);g.up(2,825);
        eq("cancel also invalidates previous tap","left+","left-","move:15,0");
        g.down(10,0,0,1000);moveFinger(10,50000,-50000);
        if(!g.pendingMove())throw new AssertionError("move should be queued");
        g.flushMoves();
        if(g.pendingMove())throw new AssertionError("bounded move remainder");
        g.up(10,1050);eq("clamp extremes to protocol","move:4096,-4096");
        tap(1200,20);g.down(3,20,20,1310);moveFinger(3,40,20);
        g.down(8,48,20,1330);g.up(8,1360);g.up(3,1400);
        eq("extra finger releases automatic drag without another click","left+","left-",
                "left+","move:20,0","left-");
    }

    public static void main(String[] args){
        new TouchpadGesturesTest().clicksAndDrag();
        new TouchpadGesturesTest().chordAndScroll();
        new TouchpadGesturesTest().heldButtonsAndCancel();
        System.out.println("TouchpadGestures: clicks, retap drag, chords, 2-axis scroll, held buttons and cancellation passed");
    }
}
