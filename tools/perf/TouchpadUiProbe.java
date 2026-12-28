package app.linkloom.qa;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.os.Bundle;
import android.os.Handler;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ListView;
import android.widget.TextView;
import java.lang.reflect.Field;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONObject;

/** Runs in a disposable emulator. No real session or desktop receives these gestures. */
public final class TouchpadUiProbe extends Instrumentation {
    private Activity activity;
    private ViewGroup dock;
    private View pad;
    private TextView left;
    private final List<String> events=new ArrayList<>();
    private static final long FIXTURE=77;

    @Override public void onCreate(Bundle args){super.onCreate(args);start();}

    @Override public void onStart(){
        Bundle result=new Bundle();
        int code=Activity.RESULT_CANCELED;
        try{
            activity=startActivitySync(new Intent(Intent.ACTION_MAIN)
                    .setClassName("app.linkloom","app.linkloom.MainActivity")
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            main(()->{
                ((Handler)get("handler")).removeCallbacks((Runnable)get("tick"));
                activity.setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_PORTRAIT);
            });
            await(Configuration.ORIENTATION_PORTRAIT);
            main(()->{
                JSONObject link=new JSONObject().put("phase","ready").put("peer","Synthetic PC");
                JSONObject share=new JSONObject().put("id",FIXTURE).put("phase","sending").put("side","mobile");
                set("link",link);set("model",new JSONObject().put("link",link).put("sharing",share));
                set("seenSid",FIXTURE);set("requestSid",FIXTURE);set("showVideo",false);
                var select=activity.getClass().getDeclaredMethod("select",int.class);
                select.setAccessible(true);select.invoke(activity,2);
                dock=(ViewGroup)get("padDock");pad=(View)get("pad");left=((TextView[])get("padButtons"))[0];
                Object recognizer=field(pad,"gestures").get(pad);
                Field sink=field(recognizer,"out");
                sink.set(recognizer,Proxy.newProxyInstance(sink.getType().getClassLoader(),
                        new Class<?>[]{sink.getType()},(proxy,method,args)->{
                            switch(method.getName()){
                                case "button": events.add(args[0]+((boolean)args[1]?"+":"-"));break;
                                case "move": events.add("move");break;
                                case "wheel": events.add("wheel");break;
                                default: throw new AssertionError(method.getName());
                            }
                            return null;
                        }));
            });
            waitForIdleSync();
            main(()->{
                check(pad.getHeight()>0&&left.getHeight()>0,"portrait pad and rail layout");
                holdAndSlide();
                check(find((View)get("padTools"),"横屏触控板").performClick(),"open landscape");
            });
            await(Configuration.ORIENTATION_LANDSCAPE);
            main(()->{
                check(dock.getParent()==get("padLargeSlot")&&pad.getWidth()>pad.getHeight()
                        &&pad.getHeight()>left.getHeight(),"expanded pad fills landscape");
                check((long)get("controlId")==FIXTURE,"rotation preserves the same control session");
                chord();
                long t=SystemClock.uptimeMillis();
                send(t,0,MotionEvent.ACTION_DOWN,rail(3));
                activity.onBackPressed();
                expect("back cancels held button",List.of("LEFT+","LEFT-"));
            });
            await(Configuration.ORIENTATION_PORTRAIT);
            main(()->check(dock.getParent()==get("padHome")&&(long)get("controlId")==FIXTURE,
                    "back restores portrait without disconnecting"));
            frameRatePicker();
            code=Activity.RESULT_OK;
            result.putString("stream","TouchpadUiProbe: portrait, split rail + drag, landscape, back/release, FPS options and legacy fallback passed\n");
        }catch(Throwable error){
            result.putString("stream",android.util.Log.getStackTraceString(error));
        }
        finish(code,result);
    }

    private void frameRatePicker()throws Throwable{
        main(()->{
            JSONObject link=(JSONObject)get("link");
            link.put("extra",new JSONObject().put("caps",new JSONObject().put("frame_rate",true))
                    .put("view",new JSONObject().put("frame_rate","10")));
            ((JSONObject)get("model")).getJSONObject("sharing").put("side","view");
            set("showVideo",true);
            var expand=activity.getClass().getDeclaredMethod("expand",boolean.class);
            expand.setAccessible(true);
            expand.invoke(activity,true);
            check(find((View)get("theater"),"更多").performClick(),"open viewer tools");
        });
        waitForIdleSync();
        main(()->{
            ListView menu=((AlertDialog)get("optionsDialog")).getListView();
            int position=findItem(menu,"帧率上限 · 10 fps");
            check(position>=0,"viewer tools show the current negotiated rate");
            menu.performItemClick(menu.getChildAt(position),position,menu.getAdapter().getItemId(position));
        });
        waitForIdleSync();
        main(()->{
            AlertDialog picker=(AlertDialog)get("optionsDialog");
            ListView list=picker.getListView();
            check(list.getCheckedItemPosition()==2&&list.getCount()==4
                    &&findItem(list,"自动")==0&&findItem(list,"5 fps")==1&&findItem(list,"15 fps")==3,
                    "four presets and selected rate");
            picker.dismiss();
            ((JSONObject)get("link")).getJSONObject("extra").getJSONObject("caps").put("frame_rate",false);
            check(find((View)get("theater"),"更多").performClick(),"open tools on a legacy link");
            AlertDialog legacy=(AlertDialog)get("optionsDialog");
            check(findItem(legacy.getListView(),"帧率上限 · 10 fps")==-1,"legacy peer hides the FPS picker");
            legacy.dismiss();
        });
    }

    private static int findItem(ListView list,String text){
        for(int i=0;i<list.getCount();i++)if(text.equals(list.getAdapter().getItem(i)))return i;
        return -1;
    }

    private void holdAndSlide(){
        long t=SystemClock.uptimeMillis();
        Point button=rail(3),p=new Point(12,30,30),q=new Point(12,80,30);
        send(t,0,MotionEvent.ACTION_DOWN,button);
        send(t,10,MotionEvent.ACTION_POINTER_DOWN|(1<<MotionEvent.ACTION_POINTER_INDEX_SHIFT),button,p);
        send(t,35,MotionEvent.ACTION_MOVE,button,q);
        send(t,60,MotionEvent.ACTION_POINTER_UP,button,q);
        send(t,80,MotionEvent.ACTION_UP,q);
        expect("real split touch: hold with first finger and slide with second",List.of("LEFT+","move","LEFT-"));
    }
    private void chord(){
        long t=SystemClock.uptimeMillis();
        Point p=new Point(3,28,27),q=new Point(12,65,33);
        send(t,0,MotionEvent.ACTION_DOWN,p);
        send(t,15,MotionEvent.ACTION_POINTER_DOWN|(1<<MotionEvent.ACTION_POINTER_INDEX_SHIFT),p,q);
        send(t,45,MotionEvent.ACTION_POINTER_UP|(1<<MotionEvent.ACTION_POINTER_INDEX_SHIFT),p,q);
        send(t,70,MotionEvent.ACTION_UP,p);
        expect("two fingers on the actual view",List.of("RIGHT+","RIGHT-"));
    }
    private Point rail(int id){
        ViewGroup row=(ViewGroup)left.getParent();
        return new Point(id,row.getLeft()+left.getLeft()+left.getWidth()/2f,
                row.getTop()+left.getTop()+left.getHeight()/2f);
    }
    private static final class Point{
        final int id;
        final float x,y;
        Point(int id,float x,float y){this.id=id;this.x=x;this.y=y;}
    }
    private void send(long start,int offset,int action,Point... coords){
        MotionEvent.PointerProperties[] ids=new MotionEvent.PointerProperties[coords.length];
        MotionEvent.PointerCoords[] points=new MotionEvent.PointerCoords[coords.length];
        for(int i=0;i<coords.length;i++){
            ids[i]=new MotionEvent.PointerProperties();ids[i].id=coords[i].id;
            ids[i].toolType=MotionEvent.TOOL_TYPE_FINGER;
            points[i]=new MotionEvent.PointerCoords();points[i].x=coords[i].x;points[i].y=coords[i].y;
            points[i].size=points[i].pressure=1;
        }
        MotionEvent e=MotionEvent.obtain(start,start+offset,action,coords.length,ids,points,
                0,0,1,1,0,0,InputDevice.SOURCE_TOUCHSCREEN,0);
        try{check(dock.dispatchTouchEvent(e),"unhandled touch "+action);}
        finally{e.recycle();}
    }
    private void expect(String label,List<String> expected){
        check(events.equals(expected),label+": "+events+" != "+expected);
        events.clear();
    }
    private void await(int orientation)throws Throwable{
        long until=SystemClock.uptimeMillis()+10000;
        do{
            waitForIdleSync();
            boolean[] matches={false};
            main(()->matches[0]=activity.hasWindowFocus()&&activity.getResources().getConfiguration()
                    .orientation==orientation);
            if(matches[0])return;
            SystemClock.sleep(60);
        }while(SystemClock.uptimeMillis()<until);
        throw new AssertionError("orientation / focus did not settle: "+orientation);
    }
    private static View find(View view,String text){
        if(view instanceof TextView&&((TextView)view).getText().toString().equals(text))return view;
        if(view instanceof ViewGroup){
            ViewGroup group=(ViewGroup)view;
            for(int i=0;i<group.getChildCount();i++){
                View match=find(group.getChildAt(i),text);
                if(match!=null)return match;
            }
        }
        return null;
    }
    private static Field field(Object object,String name)throws ReflectiveOperationException{
        Field f=object.getClass().getDeclaredField(name);f.setAccessible(true);return f;
    }
    private Object get(String name)throws ReflectiveOperationException{return field(activity,name).get(activity);}
    private void set(String name,Object value)throws ReflectiveOperationException{field(activity,name).set(activity,value);}
    private static void check(boolean ok,String reason){if(!ok)throw new AssertionError(reason);}
    private interface Checked {void run()throws Exception;}
    private void main(Checked task)throws Throwable{
        Throwable[] error={null};
        runOnMainSync(()->{try{task.run();}catch(Throwable thrown){error[0]=thrown;}});
        if(error[0]!=null)throw error[0];
    }
}
