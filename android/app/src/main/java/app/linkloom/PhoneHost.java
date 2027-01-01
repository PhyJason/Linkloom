package app.linkloom;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityServiceInfo;
import android.accessibilityservice.GestureDescription;
import android.app.*;
import android.content.*;
import android.content.pm.ApplicationInfo;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.drawable.Icon;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionConfig;
import android.media.projection.MediaProjectionManager;
import android.os.*;
import android.provider.Settings;
import android.util.DisplayMetrics;
import android.view.Display;
import android.view.accessibility.AccessibilityEvent;
import android.widget.Toast;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.nio.Buffer;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.HashMap;
import java.util.Locale;
import java.util.TreeMap;

/**
 * A single, user-approved phone screen share. The service cannot be started by
 * the peer. A live local request and a new Android projection grant are both
 * required. No projection token, selected package, frame or input is persisted.
 */
public final class PhoneHost extends Service {
    private static final int NOTIFICATION=24602, FIRST=0x5200, LAST=0x7fff;
    private static final String CHANNEL="linkloom_projection", STOP="app.linkloom.STOP_PROJECTION";
    private static final long MAX_SESSION=10*60_000L;
    private static final Handler MAIN=new Handler(Looper.getMainLooper());
    private static int sequence=FIRST;
    private static volatile Request current;
    private static PhoneHost running;
    private static Touch touch;

    private static final class Request {
        final long sid,id,requested=now();
        final int code;
        AlertDialog picker;
        final HashMap<String,Integer> targets=new HashMap<>();
        final HashSet<ComponentName> home=new HashSet<>();
        boolean controls(){return !targets.isEmpty();}
        boolean waiting;
        Intent token;

        Request(long sid,long id){
            this.sid=sid;this.id=id;
            code=sequence++;
            if(sequence>LAST)sequence=FIRST;
        }
        boolean phase(String value){
            return current==this && BridgeService.hostPhase(sid,id,value);
        }
        void reject(){
            if(current!=this)return;
            current=null;
            token=null;
            AlertDialog dialog=picker;
            picker=null;
            // The timed request check can run after the window has detached.
            if(dialog!=null)try{dialog.dismiss();}catch(IllegalArgumentException ignored){}
            BridgeService.hostPermit(sid,id,false,false);
        }
        void check(){
            if(current!=this||running!=null)return;
            if(now()-requested>120_000||!phase("offer"))reject();
            else MAIN.postDelayed(this::check,300);
        }
    }

    private static long now(){return SystemClock.elapsedRealtime();}
    private static void message(Context c,String s){
        Toast.makeText(c.getApplicationContext(),s,Toast.LENGTH_LONG).show();
    }
    public static boolean active(long sid,long id){
        Request q=current;
        return q!=null && q.sid==sid && q.id==id;
    }
    static void dismissPicker(Activity owner){
        Request q=current;
        // The system projection prompt itself pauses the activity. Only
        // reject an app-owned picker, never an outstanding system result.
        if(q!=null&&q.picker!=null&&q.picker.getOwnerActivity()==owner)q.reject();
    }
    public static boolean canControl(Context c){return touch!=null;}
    public static void settings(Activity a){
        try{a.startActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS));}
        catch(RuntimeException e){message(a,"请在系统无障碍设置中找到「连屿 · 远程触控」。");}
    }
    private static boolean unlocked(Context c){
        KeyguardManager k=c.getSystemService(KeyguardManager.class);
        return c.getSystemService(PowerManager.class).isInteractive()
                &&!k.isKeyguardLocked()&&!k.isDeviceLocked();
    }
    private static boolean notices(Context c){
        NotificationManager n=c.getSystemService(NotificationManager.class);
        NotificationChannel channel=n.getNotificationChannel(CHANNEL);
        return n.areNotificationsEnabled()&&channel!=null&&channel.getImportance()!=NotificationManager.IMPORTANCE_NONE;
    }

    /** Called on the foreground Activity after local approval or for an approved connection.
     *  Android always asks for a new projection grant; touch requires a local app scope. */
    public static void request(Activity a,long sid,long id,boolean control){
        if(current!=null || !BridgeService.hostPhase(sid,id,"offer"))return;
        Request q=new Request(sid,id);
        current=q;
        try{
            NotificationChannel channel=new NotificationChannel(CHANNEL,"手机屏幕共享",NotificationManager.IMPORTANCE_DEFAULT);
            channel.setShowBadge(false);
            a.getSystemService(NotificationManager.class).createNotificationChannel(channel);
            if(!notices(a)){
                message(a,"请先允许连屿的通知和「手机屏幕共享」通知，以便随时停止。");
                q.reject();return;
            }
            if(!unlocked(a)||a.isInMultiWindowMode()||a.isInPictureInPictureMode()){
                message(a,"请先解锁手机，退出分屏或悬浮窗口。");q.reject();return;
            }
            q.check();
            if(control)choose(a,q);else project(a,q);
        }catch(RuntimeException e){q.reject();message(a,"无法请求系统投屏，请重试。");}
    }
    private static void choose(Activity a,Request q){
        if(!q.phase("offer")){q.reject();return;}
        if(!canControl(a)){
            q.reject();message(a,"触控未启用。可改用仅观看。");return;
        }
        // Freeze the list locally, for this grant only. A newly installed app
        // must not silently become eligible halfway through an existing grant.
        PackageManager pm=a.getPackageManager();
        TreeMap<String,String> apps=new TreeMap<>();
        HashMap<String,Integer> eligible=new HashMap<>();
        ResolveInfo home=pm.resolveActivity(new Intent(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_HOME),PackageManager.MATCH_DEFAULT_ONLY);
        String desktop="";
        if(home!=null&&home.activityInfo!=null){
            ActivityInfo act=home.activityInfo;
            if(!"android".equals(act.packageName)&&!a.getPackageName().equals(act.packageName)
                    &&!sensitive(act.name)){
                desktop=act.packageName;
                q.home.add(new ComponentName(desktop,act.name));
                if(act.targetActivity!=null)q.home.add(new ComponentName(desktop,act.targetActivity));
                eligible.put(desktop,act.applicationInfo.uid);
                apps.put(desktop,"默认桌面 · "+desktop);
            }
        }
        Intent launcher=new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        for(ResolveInfo info:pm.queryIntentActivities(launcher,0)){
            ApplicationInfo ai=info.activityInfo.applicationInfo;
            if(ai.packageName.equals(desktop)||sensitive(ai.packageName)
                    ||(ai.flags&(ApplicationInfo.FLAG_SYSTEM|ApplicationInfo.FLAG_UPDATED_SYSTEM_APP))!=0
                    ||ai.uid<10000||a.getPackageName().equals(ai.packageName)
                    ||pm.checkSignatures(ai.packageName,"android")==PackageManager.SIGNATURE_MATCH)continue;
            String label=ai.loadLabel(pm).toString().replaceAll("\\p{C}","");
            if(sensitive(label))continue;
            apps.put(ai.packageName,label+"  ·  "+ai.packageName);
            eligible.put(ai.packageName,ai.uid);
        }
        if(apps.isEmpty()){
            message(a,"没有可识别的普通应用或桌面，请改用仅观看。");q.reject();return;
        }
        q.picker=new AlertDialog.Builder(a)
                .setTitle("本次允许操作哪些界面？")
                .setMessage((desktop.isEmpty()?"没有默认桌面，本次只支持普通应用。":"电脑可在默认桌面切换普通应用。")
                        +"可点按、滑动、返回和回到主页。\n\n触控范围不裁剪共享画面。窗口过滤不等于安全隔离，请关闭私人通知，避免分屏、悬浮窗和敏感应用。")
                .setNegativeButton("拒绝",(d,i)->q.reject())
                .setNeutralButton("自行勾选",(d,i)->{
                    if(!q.phase("offer")||a.isFinishing()||a.isDestroyed()){q.reject();return;}
                    try{chooseSubset(a,q,apps,eligible);}
                    catch(RuntimeException e){q.reject();message(a,"无法显示操作范围，请重试。");}
                })
                .setPositiveButton(desktop.isEmpty()?"普通应用":"桌面和普通应用",(d,i)->{
                    q.picker=null;
                    q.targets.putAll(eligible);
                    project(a,q);
                }).setOnCancelListener(d->q.reject()).show();
        protectPicker(a,q.picker);
    }
    private static void chooseSubset(Activity a,Request q,TreeMap<String,String> apps,HashMap<String,Integer> eligible){
        ArrayList<String> keys=new ArrayList<>(apps.keySet());
        boolean[] choices=new boolean[keys.size()];
        q.picker=new AlertDialog.Builder(a)
                .setTitle("只允许勾选项 · 可多选")
                .setMultiChoiceItems(apps.values().toArray(new String[0]),choices,(d,i,on)->choices[i]=on)
                .setPositiveButton("继续投屏",(d,i)->{
                    q.picker=null;
                    for(int j=0;j<choices.length;j++)if(choices[j]){
                        String name=keys.get(j);q.targets.put(name,eligible.get(name));
                    }
                    if(!q.controls()){message(a,"未选择允许范围，已取消。");q.reject();return;}
                    project(a,q);
                })
                .setNegativeButton("拒绝",(d,i)->q.reject())
                .setOnCancelListener(d->q.reject()).show();
        q.picker.getListView().setFilterTouchesWhenObscured(true);
        protectPicker(a,q.picker);
    }
    private static void protectPicker(Activity owner,AlertDialog picker){
        picker.setOwnerActivity(owner);
        picker.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
        for(int which:new int[]{AlertDialog.BUTTON_POSITIVE,AlertDialog.BUTTON_NEUTRAL}){
            if(picker.getButton(which)!=null)picker.getButton(which).setFilterTouchesWhenObscured(true);
        }
    }
    // Additional exclusions, not a guarantee that arbitrary third-party screens
    // are safe. The phone user is warned before approving and can narrow access.
    private static boolean sensitive(String name){
        String lower=name.toLowerCase(Locale.ROOT);
        for(String term:new String[]{"bank","wallet","payment","alipay","paypal","payactivity","payui","checkout",
                "banking","authenticat","password","passkey","login","sign_in","signin","unlock","credential",
                "keyguard","biometric","fingerprint","permission","installer","settings","security","systemui",
                "银行","钱包","支付","验证器","密码","授权","安全中心","设置"}){
            if(lower.contains(term))return true;
        }
        return false;
    }
    private static void project(Activity a,Request q){
        if(!q.phase("offer")||a.isFinishing()||a.isDestroyed()){q.reject();return;}
        try{
            MediaProjectionManager manager=a.getSystemService(MediaProjectionManager.class);
            Intent intent=Build.VERSION.SDK_INT>=34
                    ?manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
                    :manager.createScreenCaptureIntent();
            q.waiting=true;
            a.startActivityForResult(intent,q.code);
        }catch(RuntimeException e){q.reject();message(a,"系统不支持本次屏幕共享。");}
    }
    public static boolean onResult(Activity a,int code,int result,Intent data){
        if(code<FIRST||code>LAST)return false;
        Request q=current;
        if(q==null||code!=q.code||!q.waiting)return true;
        q.waiting=false;
        try{
            if(result!=Activity.RESULT_OK||data==null||!q.phase("offer")||!unlocked(a)){
                q.reject();return true;
            }
            q.token=data;
            a.startForegroundService(new Intent(a,PhoneHost.class).putExtra("ticket",q.code));
        }catch(RuntimeException e){
            q.reject();message(a,"系统未允许启动屏幕共享服务。");
        }
        return true;
    }
    public static void cancel(){
        Request q=current;
        if(q==null)return;
        if(Looper.myLooper()!=Looper.getMainLooper()){
            MAIN.post(()->{if(current==q)cancel();});return;
        }
        if(running!=null)running.end(null);
        else q.reject();
    }

    private Request session;
    private MediaProjection projection;
    private VirtualDisplay display;
    private Display source;
    private DisplayMetrics screen;
    private int rotation;
    private ImageReader reader;
    private HandlerThread encoder;
    private Handler worker;
    private boolean registered,permitted,allowTouch;
    private volatile boolean live;
    private long start;
    private volatile long lastFrame,lastImage;
    private final BroadcastReceiver off=new BroadcastReceiver(){
        @Override public void onReceive(Context c,Intent i){end("手机已关屏，已停止共享。");}
    };
    private final MediaProjection.Callback events=new MediaProjection.Callback(){
        @Override public void onStop(){end(null);}
        @Override public void onCapturedContentVisibilityChanged(boolean visible){
            if(!visible)end("共享内容已不可见，已停止投屏。");
        }
        @Override public void onCapturedContentResize(int w,int h){
            if(running!=PhoneHost.this)return;
            boolean full=w==screen.widthPixels&&h==screen.heightPixels;
            if(!permitted)permit(full);
            else if(allowTouch&&!full)end("投屏范围已改变。请使用全屏重新连接。");
        }
    };

    @Override public IBinder onBind(Intent i){return null;}
    @Override public int onStartCommand(Intent i,int flags,int startId){
        Request q=current;
        int ticket=i==null?-1:i.getIntExtra("ticket",-1);
        // STOP uses PendingIntent.getService(), not startForegroundService().
        if(i==null||STOP.equals(i.getAction())){
            if(q!=null&&ticket==q.code)cancel();
            if(running==null)stopSelf(startId);
            return START_NOT_STICKY;
        }
        if(running!=null)return START_NOT_STICKY;
        try{
            // onResult starts this service only after Android grants consent.
            // Even if that offer was just cancelled, complete foreground
            // promotion first. Never consume a stale or mismatched grant.
            Notification n=notification(ticket,"正在准备共享 · 点按返回连屿");
            if(Build.VERSION.SDK_INT>=29)startForeground(NOTIFICATION,n,ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
            else startForeground(NOTIFICATION,n);
            if(q==null||ticket!=q.code){
                stopForeground(STOP_FOREGROUND_REMOVE);stopSelf(startId);return START_NOT_STICKY;
            }
            session=q;running=this;start=now();
            Intent grant=q.token;q.token=null;
            if(grant==null||!q.phase("offer")||!unlocked(this)||!notices(this)){end(null);return START_NOT_STICKY;}
            IntentFilter f=new IntentFilter(Intent.ACTION_SCREEN_OFF);
            if(Build.VERSION.SDK_INT>=33)registerReceiver(off,f,Context.RECEIVER_NOT_EXPORTED);
            else registerReceiver(off,f);
            registered=true;
            projection=getSystemService(MediaProjectionManager.class).getMediaProjection(Activity.RESULT_OK,grant);
            if(projection==null)throw new IllegalStateException();
            projection.registerCallback(events,MAIN);
            source=getSystemService(DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY);
            screen=new DisplayMetrics();source.getRealMetrics(screen);rotation=source.getRotation();
            int sw=screen.widthPixels,sh=screen.heightPixels;
            float scale=Math.min(1f,1280f/Math.max(sw,sh));
            int w=Math.round(sw*scale),h=Math.round(sh*scale);
            reader=ImageReader.newInstance(w,h,PixelFormat.RGBA_8888,3);
            display=projection.createVirtualDisplay("连屿 · 手机共享",w,h,screen.densityDpi,
                    DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,reader.getSurface(),null,MAIN);
            if(display==null)throw new IllegalStateException();
            if(Build.VERSION.SDK_INT<34||!q.controls())permit(true);
            else MAIN.postDelayed(()->{if(running==this&&!permitted)permit(false);},1500);
            MAIN.post(poll);
        }catch(RuntimeException e){
            String explanation="无法创建投屏，请检查系统授权。";
            if(running==this)end(explanation);
            else{
                if(q!=null&&ticket==q.code)q.reject();
                stopSelf(startId);
                message(this,explanation);
            }
        }
        return START_NOT_STICKY;
    }

    private Notification notification(int ticket,String detail){
        Intent i=new Intent(this,PhoneHost.class).setAction(STOP).putExtra("ticket",ticket);
        PendingIntent stop=PendingIntent.getService(this,ticket,i,
                PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
        Notification.Builder b=new Notification.Builder(this,CHANNEL)
                .setSmallIcon(R.drawable.ic_status).setContentTitle(allowTouch?"正在共享手机屏幕和触控":"正在共享手机屏幕")
                .setContentText(detail).setContentIntent(LinkWidget.open(this)).setDeleteIntent(stop)
                .setOngoing(true).setOnlyAlertOnce(true).setShowWhen(false).setColor(0xffbc3036)
                .setCategory(Notification.CATEGORY_SERVICE).setVisibility(Notification.VISIBILITY_PUBLIC)
                .addAction(new Notification.Action.Builder(Icon.createWithResource(this,R.drawable.ic_status),"立即停止",stop).build());
        if(Build.VERSION.SDK_INT>=31)b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return b.build();
    }
    private void permit(boolean full){
        if(running!=this||permitted)return;
        if(!session.phase("offer")){end(null);return;}
        allowTouch=full&&session.controls()&&canControl(this);
        try{
            if(allowTouch)touch.listen(true);
            getSystemService(NotificationManager.class).notify(NOTIFICATION,
                    notification(session.code,(allowTouch?"远程触控":"仅观看")+" · 最多 10 分钟 · 点按返回连屿"));
            if(allowTouch)message(this,"请先回到桌面或打开已允许的应用。随时可从通知停止。");
            else if(session.controls())message(this,"无法确认全屏坐标或触控权限，仅共享画面。");
            permitted=true;
            BridgeService.hostPermit(session.sid,session.id,true,allowTouch);
        }catch(RuntimeException e){end("无法开启共享，请重新连接。");}
    }

    private final Runnable poll=new Runnable(){
        @Override public void run(){
            if(running!=PhoneHost.this)return;
            try{
                if(!unlocked(PhoneHost.this)||!notices(PhoneHost.this)){end(null);return;}
                if(now()-start>=MAX_SESSION){end("手机屏幕共享已满 10 分钟。");return;}
                if(!geometry()){end("屏幕方向或尺寸已变，请重新申请投屏。");return;}
                if(!session.phase("receiving")){
                    if(live||now()-start>5000||!session.phase("offer")){end(null);return;}
                    MAIN.postDelayed(this,60);return;
                }
                if(!permitted){end(null);return;}
                if(!live){
                    live=true;
                    encoder=new HandlerThread("linkloom-display");
                    encoder.start();worker=new Handler(encoder.getLooper());
                    worker.post(new Frames(reader,session));
                }
                if(now()-start>6000&&now()-lastFrame>5000){end("无法取得手机画面，请重新申请。");return;}
                if(allowTouch){
                    if(touch==null){end("触控服务已关闭。");return;}
                    String input=BridgeService.hostInput(session.sid,session.id);
                    if(input!=null&&!input.isEmpty())touch.send(PhoneHost.this,input);
                }
                MAIN.postDelayed(this,allowTouch?55:150);
            }catch(RuntimeException|LinkageError e){end("手机投屏已停止。");}
        }
    };
    private boolean geometry(){
        if(!source.isValid()||rotation!=source.getRotation())return false;
        DisplayMetrics m=new DisplayMetrics();source.getRealMetrics(m);
        return m.widthPixels==screen.widthPixels&&m.heightPixels==screen.heightPixels;
    }
    private void end(String explanation){
        if(running!=this)return;
        running=null;
        current=null;
        live=false;
        MAIN.removeCallbacks(poll);
        if(allowTouch&&touch!=null){
            try{touch.listen(false);}catch(RuntimeException ignored){}
        }
        if(permitted)BridgeService.hostStop(session.sid,session.id);
        else BridgeService.hostPermit(session.sid,session.id,false,false);
        if(registered){
            try{unregisterReceiver(off);}catch(IllegalArgumentException ignored){}
            registered=false;
        }
        try{if(projection!=null)projection.unregisterCallback(events);}catch(RuntimeException ignored){}
        try{if(display!=null)display.release();}catch(RuntimeException ignored){}
        if(reader!=null){
            if(worker!=null){worker.post(reader::close);encoder.quitSafely();}
            else reader.close();
        }
        if(projection!=null){
            try{projection.stop();}catch(RuntimeException ignored){}
        }
        stopForeground(STOP_FOREGROUND_REMOVE);stopSelf();
        if(explanation!=null)message(this,explanation);
    }
    @Override public void onDestroy(){end(null);super.onDestroy();}

    // Read only the latest image at a bounded rate; no audio, screenshots or files.
    private static final class EncodedFrame extends ByteArrayOutputStream {
        EncodedFrame(){super(96*1024);}
        // Only the encoder worker holds this buffer. The bridge reads and
        // copies its used bytes synchronously before any subsequent reset.
        boolean send(Request q){return BridgeService.hostFrame(q.sid,q.id,buf,count);}
    }

    // One worker and one projection only. The packed buffer owns its bytes;
    // never retain an Image plane after that Image has been released.
    static final class Pixels {
        private ByteBuffer packed;
        private int width,height,misses,skip;
        private boolean saved;

        private static void window(ByteBuffer bytes,int from,int to){
            ((Buffer)bytes).clear().limit(to).position(from);
        }

        // A null result means every visible RGBA byte is unchanged. Row
        // padding is not displayed and is neither cached nor compared.
        ByteBuffer prepare(ByteBuffer image,int w,int h,int stride){
            if(w<1||h<1||w>1280||h>1280||stride<w*4)
                throw new IllegalArgumentException("invalid RGBA dimensions");
            int row=w*4, size=row*h, at=image.position();
            // Android may map only through the last visible byte, not the last
            // row's padding. Check the original limit before adjusting slices.
            if((long)(h-1)*stride+row>image.remaining())
                throw new IllegalArgumentException("truncated RGBA plane");
            ByteBuffer input=image.duplicate();
            boolean track=skip==0;
            if(track&&saved&&w==width&&h==height){
                boolean equal=true;
                if(stride==row){
                    window(packed,0,size);
                    window(input,at,at+size);
                    equal=packed.equals(input);
                }else{
                    for(int y=0;y<h&&equal;y++){
                        window(packed,y*row,(y+1)*row);
                        int p=at+y*stride;
                        window(input,p,p+row);
                        equal=packed.equals(input);
                    }
                }
                if(equal){misses=0;return null;}
                if(++misses==3){skip=12;track=false;misses=0;}
            }else if(track){
                misses=0;
            }
            if(!track)skip--;
            saved=track;
            width=w;height=h;
            if(!track&&stride==row){
                window(input,at,at+size);
                return input;
            }
            // Padded rows already required a tight buffer in the normal
            // encoder path. Reuse it for comparison on the next frame.
            if(packed==null||packed.capacity()!=size)packed=ByteBuffer.allocateDirect(size);
            ((Buffer)packed).clear();
            if(stride==row){
                window(input,at,at+size);
                packed.put(input);
            }else{
                for(int y=0;y<h;y++){
                    int p=at+y*stride;
                    window(input,p,p+row);
                    packed.put(input);
                }
            }
            ((Buffer)packed).flip();
            return packed;
        }
    }

    private final class Frames implements Runnable {
        private final Request request;
        private final ImageReader images;
        private final EncodedFrame bytes=new EncodedFrame();
        private final int[] qualities={72,46,28,14};
        private final Pixels rgba=new Pixels();
        private Bitmap bitmap;
        Frames(ImageReader images,Request request){
            this.images=images;this.request=request;
        }
        private boolean jpeg(Image image){
            int w=image.getWidth(),h=image.getHeight();
            Image.Plane plane=image.getPlanes()[0];
            if(plane.getPixelStride()!=4)throw new IllegalArgumentException();
            ByteBuffer pixels=rgba.prepare(plane.getBuffer(),w,h,plane.getRowStride());
            if(pixels==null)return false;
            if(bitmap==null)bitmap=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
            else if(bitmap.getWidth()!=w||bitmap.getHeight()!=h)throw new IllegalArgumentException();
            bitmap.copyPixelsFromBuffer(pixels);
            for(int quality:qualities){
                bytes.reset();
                if(bitmap.compress(Bitmap.CompressFormat.JPEG,quality,bytes)&&bytes.size()<=400*1024)
                    return true;
            }
            throw new IllegalStateException();
        }
        private boolean valid(){
            return current==request&&live&&unlocked(PhoneHost.this)&&geometry()&&request.phase("receiving");
        }
        @Override public void run(){
            long start=now();
            try{
                if(!valid())return;
                boolean changed;
                try(Image im=images.acquireLatestImage()){
                    changed=false;
                    if(im!=null){lastImage=now();changed=jpeg(im);}
                }
                // Static phone displays do not always produce new buffers.
                if(valid()&&bytes.size()!=0&&(changed||now()-lastFrame>=850)){
                    if(!bytes.send(request)){
                        MAIN.post(()->{if(current==request)end(null);});return;
                    }
                    lastFrame=now();
                }
                if(valid()){
                    int interval=BridgeService.hostInterval(request.sid,request.id);
                    worker.postDelayed(this,Math.max(1,interval-(now()-start)));
                }
            }catch(RuntimeException|LinkageError|OutOfMemoryError e){
                MAIN.post(()->{if(current==request)end("画面编码失败，已停止共享。");});
            }
        }
    }

    /**
     * No node, screenshot, key or text access. Back and home are the only
     * allowed navigation actions. Window transitions are used as a fail-closed
     * local gate; no application names or event data leave the phone.
     */
    public static final class Touch extends AccessibilityService {
        private boolean allowedWindow;
        private long changed,busyUntil,subscribed;
        @Override protected void onServiceConnected(){
            super.onServiceConnected();touch=this;listen(false);
        }
        private void listen(boolean enable){
            allowedWindow=false;changed=now();subscribed=SystemClock.uptimeMillis();
            AccessibilityServiceInfo info=getServiceInfo();
            if(info!=null){
                info.eventTypes=enable?AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED:0;
                setServiceInfo(info);
            }
        }
        @Override public void onAccessibilityEvent(AccessibilityEvent event){
            if(touch!=this||running==null||!running.allowTouch||event==null
                    ||event.getEventTime()<subscribed)return;
            changed=now();
            allowedWindow=false;
            CharSequence name=event.getPackageName(),activity=event.getClassName();
            if(name==null||activity==null||event.getWindowId()<0||event.isPassword()||!event.isFullScreen()
                    ||(Build.VERSION.SDK_INT>=33&&event.getDisplayId()!=Display.DEFAULT_DISPLAY)
                    ||(Build.VERSION.SDK_INT>=34&&event.isAccessibilityDataSensitive()))return;
            Request scope=running.session;
            String pkg=name.toString();
            Integer uid=scope.targets.get(pkg);
            if(uid==null||pkg.equals(getPackageName())||sensitive(activity.toString()))return;
            ComponentName component=new ComponentName(pkg,activity.toString());
            try{
                ActivityInfo act=getPackageManager().getActivityInfo(component,0);
                if(!act.enabled||act.applicationInfo.uid!=uid)return;
                for(ComponentName desktop:scope.home){
                    if(desktop.getPackageName().equals(pkg)){
                        allowedWindow=scope.home.contains(component);return;
                    }
                }
                allowedWindow=(act.applicationInfo.flags&(ApplicationInfo.FLAG_SYSTEM|ApplicationInfo.FLAG_UPDATED_SYSTEM_APP))==0;
            }catch(PackageManager.NameNotFoundException|RuntimeException ignored){/* unrecognized window */}
        }
        @Override public void onInterrupt(){allowedWindow=false;}
        @Override public boolean onUnbind(Intent intent){
            disconnect();return super.onUnbind(intent);
        }
        @Override public void onDestroy(){disconnect();super.onDestroy();}
        private void disconnect(){
            if(touch!=this)return;
            touch=null;allowedWindow=false;
            if(running!=null&&running.allowTouch)running.end(null);
        }
        private static float coord(JSONObject data,String key,int size,float margin) throws JSONException {
            int n=data.getInt(key);
            float p=n*(size-1f)/65535f;
            if(n<0||n>65535||p<margin||p>=size-margin)throw new JSONException("edge");
            return p;
        }
        private void send(PhoneHost host,String input){
            if(host!=running||!host.allowTouch||!host.live||!allowedWindow||now()-changed<500
                    ||host.lastImage<changed-180||host.lastFrame<=changed
                    ||now()-host.lastFrame>2000||now()<busyUntil)return;
            try{
                JSONObject data=new JSONObject(input);
                if(data.has("nav")){
                    if(data.length()!=1||!host.session.phase("receiving")||!unlocked(this)||!host.geometry())return;
                    String nav=data.getString("nav");
                    if(!"home".equals(nav)&&!"back".equals(nav))return;
                    if("home".equals(nav)&&host.session.home.stream().noneMatch(
                            h->host.session.targets.containsKey(h.getPackageName())))return;
                    if(performGlobalAction("home".equals(nav)?GLOBAL_ACTION_HOME:GLOBAL_ACTION_BACK))
                        busyUntil=now()+600;
                    return;
                }
                DisplayMetrics s=host.screen;
                float dx=24*s.density,dy=52*s.density;
                float x=coord(data,"x",s.widthPixels,dx);
                float y=coord(data,"y",s.heightPixels,dy);
                float tx=coord(data,"toX",s.widthPixels,dx);
                float ty=coord(data,"toY",s.heightPixels,dy);
                int ms=Math.min(650,Math.max(48,data.getInt("ms")));
                Path path=new Path();path.moveTo(x,y);
                if(x!=tx||y!=ty)path.lineTo(tx,ty);
                GestureDescription g=new GestureDescription.Builder()
                        .addStroke(new GestureDescription.StrokeDescription(path,0,ms)).build();
                if(!host.session.phase("receiving")||!unlocked(this)||!host.geometry())return;
                if(dispatchGesture(g,null,null))busyUntil=now()+ms+35;
            }catch(JSONException ignored){ /* Out-of-bounds/edge and malformed gestures are discarded. */ }
        }
    }
}
