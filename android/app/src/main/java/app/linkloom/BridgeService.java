package app.linkloom;

import android.app.*;
import android.appwidget.AppWidgetManager;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.database.Cursor;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.*;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.widget.Toast;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Foreground companion for a voluntary, user-visible connection.
 * Screen projection has a separate service, consent and stop notification.
 */
public final class BridgeService extends Service {
    private static final String CHANNEL="linkloom_session", EXIT="app.linkloom.STOP";
    private static final int NOTIFICATION=24601, PICK=756;
    private static final Handler MAIN=new Handler(Looper.getMainLooper());
    private static volatile BridgeService active;
    private static volatile boolean stopped;
    private static final Object NATIVE=new Object();

    private static native void nativeInit(String name,String receivePath,boolean encrypted);
    private static native String nativeSnapshot();
    private static native void nativeAction(String json);
    private static native void nativeStop();
    private static native long nativeBeginFrameWait();
    private static native void nativeEndFrameWait(long ticket);
    private static native byte[] nativeAwaitFrame(long sid,long id,long ticket);
    private static native boolean nativeHostFrame(long sid,long id,byte[] jpeg,int length);
    private static native String nativeHostInput(long sid,long id);
    private static native boolean nativeHostPhase(long sid,long id,boolean offer);

    private final ExecutorService files=Executors.newSingleThreadExecutor();
    private final AtomicBoolean staging=new AtomicBoolean();
    // Modified only by the main thread; an export is enqueued once, even on failure.
    private final Set<String> attempted=new HashSet<>();
    private final Set<Path> staged=Collections.synchronizedSet(new HashSet<>());
    private WifiManager.MulticastLock multicast;
    private File received;
    private Path outbox;
    private boolean initialized, queueObserved;
    private volatile boolean alive;
    private volatile long renderedSid;
    private String lastStatus="";
    private long lastNotified;

    public static void launch(Activity a){
        if(active!=null)return;
        stopped=false;
        try{a.startForegroundService(new Intent(a,BridgeService.class));}
        catch(RuntimeException err){stopped=true;Toast.makeText(a,"无法启动连接服务，请检查系统限制",Toast.LENGTH_LONG).show();}
    }

    static boolean stopped(){return stopped;}

    static long beginFrameWait(){
        BridgeService s=active;
        return s==null||!s.alive?0:nativeBeginFrameWait();
    }
    static void endFrameWait(long ticket){
        if(ticket!=0)nativeEndFrameWait(ticket);
    }
    static byte[] awaitFrame(long sid,long id,long ticket){
        // The decoder may sleep in native code. Never hold NATIVE while
        // waiting: input, shutdown and service snapshots must continue.
        return active==null?null:nativeAwaitFrame(sid,id,ticket);
    }
    static boolean hostFrame(long sid,long id,byte[] jpeg,int length){
        synchronized(NATIVE){
            return active!=null && jpeg!=null && nativeHostFrame(sid,id,jpeg,length);
        }
    }
    static String hostInput(long sid,long id){
        synchronized(NATIVE){
            return active==null?"":nativeHostInput(sid,id);
        }
    }
    static boolean hostPhase(long sid,long id,String phase){
        synchronized(NATIVE){
            return active!=null && ("offer".equals(phase)||"receiving".equals(phase))
                    && nativeHostPhase(sid,id,"offer".equals(phase));
        }
    }
    static void hostPermit(long sid,long id,boolean ok,boolean control){
        BridgeService s=active;
        if(s==null||id<=0||id>0xffffffffL)return;
        try{s.dispatch(command("hostPermit",sid,id,control?"touch":"",ok));}
        catch(JSONException|RuntimeException e){hostStop(sid,id);}
    }
    static void hostStop(long sid,long id){
        BridgeService s=active;
        if(s==null||id<=0||id>0xffffffffL)return;
        try{s.dispatch(command("stop",sid,id,"",false));}
        catch(JSONException|RuntimeException e){s.stopSelf();}
    }

    public static void stop(Activity a){
        a.stopService(new Intent(a,BridgeService.class));
    }

    public static void pin(Activity a){
        try{
            AppWidgetManager manager=AppWidgetManager.getInstance(a);
            if(manager!=null && manager.isRequestPinAppWidgetSupported()
                    &&manager.requestPinAppWidget(new ComponentName(a,LinkWidget.class),null,null))return;
        }catch(RuntimeException ignored){}
        Toast.makeText(a,"长按桌面空白处 → 小组件 → 连屿",Toast.LENGTH_LONG).show();
    }

    private void notice(String message){
        MAIN.post(()->{
            if(active==this&&alive)Toast.makeText(this,message,Toast.LENGTH_LONG).show();
        });
    }

    private static JSONObject command(String op,long sid,long id,String value,boolean ok) throws JSONException{
        return new JSONObject().put("op",op).put("sid",sid).put("id",id)
                .put("value",value==null?"":value).put("ok",ok);
    }

    private void dispatch(JSONObject request){
        synchronized(NATIVE){
            if(alive && active==this)nativeAction(request.toString());
        }
    }

    private String read(){
        synchronized(NATIVE){
            return alive&&active==this?nativeSnapshot():"{}";
        }
    }

    /** Bind UI commands to the exact session last painted, not an unrelated newly connected peer. */
    public static String snapshot(){
        BridgeService s=active;
        if(s==null)return "{}";
        try{
            String json=s.read();
            JSONObject model=new JSONObject(json);
            s.renderedSid=model.optLong("sid");
            return s.staging.get()?model.put("packing",true).toString():json;
        }catch(JSONException|RuntimeException e){return "{}";}
    }

    public static void send(String op,int id,String value,boolean ok){
        BridgeService s=active;if(s==null||!s.alive)return;
        if(s.staging.get()&&("send".equals(op)||"clear".equals(op))){
            s.notice("正在准备文件，请稍等");return;
        }
        try{
            s.dispatch(command(op,s.renderedSid,id,value,ok));
            if("encrypt".equals(op)){
                // Persist only the setting actually accepted by the session.
                boolean encrypted=new JSONObject(s.read()).getJSONObject("config").getBoolean("encrypted");
                s.getSharedPreferences("profile",MODE_PRIVATE).edit().putBoolean("encrypted",encrypted).apply();
            }
        }
        catch(JSONException|RuntimeException e){s.notice("请求失败，请重新连接");}
    }

    static void relay(String server,String secret,boolean dial){
        BridgeService s=active;if(s==null||!s.alive)return;
        try{s.dispatch(command("relay",s.renderedSid,0,server,dial).put("extra",secret));}
        catch(JSONException|RuntimeException e){s.notice("中继请求失败，请重试");}
    }
    static void invite(String server,String secret,boolean dial,String room,String pin){
        BridgeService s=active;if(s==null||!s.alive)return;
        try{s.dispatch(command("invite",s.renderedSid,0,server,dial).put("extra",secret)
                .put("room",dial?room:"").put("pin",dial?pin:""));}
        catch(JSONException|RuntimeException e){s.notice("邀请请求失败，请重试");}
    }

    static void signIn(String origin,String user,String password){
        BridgeService s=active;if(s==null||!s.alive)return;
        try{s.dispatch(command("accountLogin",s.renderedSid,0,origin,false)
                .put("extra",user).put("pin",password));}
        catch(JSONException|RuntimeException e){s.notice("账号请求失败，请重试");}
    }

    private Notification notification(String state){
        PendingIntent stop=PendingIntent.getService(this,11,new Intent(this,BridgeService.class).setAction(EXIT),
                PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
        Notification.Builder b=new Notification.Builder(this,CHANNEL)
                .setSmallIcon(R.drawable.ic_status).setContentTitle("连屿 Linkloom")
                .setContentText(state+"  ·  点按回到连屿").setContentIntent(LinkWidget.open(this))
                .setOngoing(true).setOnlyAlertOnce(true).setShowWhen(false)
                .setCategory(Notification.CATEGORY_SERVICE).setVisibility(Notification.VISIBILITY_PRIVATE)
                .addAction(new Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this,R.drawable.ic_status),
                        "退出连屿",stop).build());
        if(Build.VERSION.SDK_INT>=31)b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return b.build();
    }

    @Override public void onCreate(){
        super.onCreate();
        try{
            NotificationManager manager=getSystemService(NotificationManager.class);
            NotificationChannel c=new NotificationChannel(CHANNEL,"连接和传输状态",NotificationManager.IMPORTANCE_LOW);
            c.setShowBadge(false);manager.createNotificationChannel(c);
            Notification n=notification("正在启动连接服务");
            if(Build.VERSION.SDK_INT>=29)startForeground(NOTIFICATION,n,ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
            else startForeground(NOTIFICATION,n);
            System.loadLibrary("linkloom");
            File downloads=getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
            if(downloads==null)downloads=new File(getFilesDir(),"Downloads");
            received=new File(downloads,"Linkloom").getCanonicalFile();
            if(!received.isDirectory()&&!received.mkdirs())throw new IOException("接收目录不可用");
            outbox=new File(getCacheDir(),"outbox").getCanonicalFile().toPath();
            Files.createDirectories(outbox);
            String generated="手机-"+UUID.randomUUID().toString().substring(0,5);
            SharedPreferences prefs=getSharedPreferences("profile",MODE_PRIVATE);
            String name=prefs.getString("name",generated);
            // This ID is an address on a private relay, never a credential.
            String deviceId=prefs.getString("deviceId","");
            if(!deviceId.matches("[1-9][0-9]{8}"))
                deviceId=String.valueOf(100000000+new java.security.SecureRandom().nextInt(900000000));
            prefs.edit().putString("name",name).putString("deviceId",deviceId).apply();
            synchronized(NATIVE){
                nativeInit(name,received.getAbsolutePath(),prefs.getBoolean("encrypted",false));
                initialized=true;
                nativeAction(command("deviceId",0,0,deviceId,false).toString());
                alive=true;active=this;
            }
            files.execute(this::removeOldStaging);
            acquireDiscovery();
            MAIN.post(statusTick);
        }catch(LinkageError|IOException|RuntimeException|JSONException e){
            Toast.makeText(this,"无法启动连屿，请检查安装包、存储空间和前台服务权限",Toast.LENGTH_LONG).show();
            stopSelf();
        }
    }
    private void acquireDiscovery(){
        try{
            WifiManager wifi=getApplicationContext().getSystemService(WifiManager.class);
            if(wifi!=null){
                multicast=wifi.createMulticastLock("linkloom:nearby");
                multicast.setReferenceCounted(false);multicast.acquire();
            }
        }catch(RuntimeException unavailable){notice("自动发现受限，可尝试手动连接");}
    }

    @Override public int onStartCommand(Intent intent,int flags,int id){
        if(intent!=null && EXIT.equals(intent.getAction()))stopSelf();
        return START_NOT_STICKY;
    }
    @Override public IBinder onBind(Intent i){return null;}

    @Override public void onDestroy(){
        MAIN.removeCallbacks(statusTick);
        PhoneHost.cancel();
        synchronized(NATIVE){
            alive=false;
            if(active==this)active=null;
            stopped=true;
            if(initialized){nativeStop();initialized=false;}
        }
        if(multicast!=null&&multicast.isHeld())multicast.release();
        files.shutdownNow();
        // Only directories created by this service for staging may be removed.
        List<Path> cleanup;
        synchronized(staged){cleanup=new ArrayList<>(staged);}
        if(!cleanup.isEmpty())new Thread(()->{
            for(Path batch:cleanup)removeBatch(batch);
        },"linkloom-file-cleanup").start();
        LinkWidget.update(this,"轻触打开");
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }

    private String status(JSONObject m){
        JSONObject link=m.optJSONObject("link");
        String phase=link==null?"":link.optString("phase");
        if("verify".equals(phase))return "等待核对验证码";
        if("dial".equals(phase))return "正在连接";
        if(!"ready".equals(phase))return "等待连接";
        JSONObject incoming=m.optJSONObject("incoming"),outgoing=m.optJSONObject("outgoing");
        if(incoming!=null&&"wait".equals(incoming.optString("phase")))return "收到文件请求";
        JSONObject k=m.optJSONObject("sharing");
        if(k!=null){
            if("phone".equals(k.optString("side"))){
                if("offer".equals(k.optString("phase")))return "电脑请求查看手机，请确认";
                return k.optBoolean("touch")?"手机正在投屏 · 已允许触控":"手机正在投屏 · 仅查看";
            }
            if("asking".equals(k.optString("phase")))return "等待电脑授权";
            return "view".equals(k.optString("side"))?"正在查看电脑桌面":"键鼠共享中";
        }
        if(staging.get())return "正在准备文件";
        if(incoming!=null||outgoing!=null){
            JSONObject j=incoming!=null?incoming:outgoing;
            if("wait".equals(j.optString("phase")))return "等待接收";
            int percent=(int)Math.min(100,j.optLong("done")*100.0/Math.max(1,j.optLong("total")));
            return (incoming!=null?"接收 ":"发送 ")+percent+"%";
        }
        return "已连接";
    }

    private final Runnable statusTick=new Runnable(){
        @Override public void run(){
            if(!alive)return;
            try{
                boolean idleBefore=!staging.get();
                JSONObject model=new JSONObject(read());
                // Once the sender releases all staged files, reclaim the cache
                // without waiting for a user to fully quit a long-lived service.
                JSONArray queue=model.optJSONArray("queue");
                if(idleBefore && queue!=null && queue.length()>0)queueObserved=true;
                if(idleBefore && queueObserved && queue!=null && queue.length()==0 && model.isNull("outgoing") && !staged.isEmpty()){
                    queueObserved=false;
                    List<Path> done;
                    synchronized(staged){done=new ArrayList<>(staged);staged.clear();}
                    files.execute(()->{for(Path path:done)removeBatch(path);});
                }
                String state=status(model);
                long now=SystemClock.elapsedRealtime();
                if(!lastStatus.equals(state)&&now-lastNotified>=1000){
                    lastNotified=now;lastStatus=state;
                    LinkWidget.update(BridgeService.this,state);
                    getSystemService(NotificationManager.class).notify(NOTIFICATION,notification(state));
                }
                JSONArray exports=model.optJSONArray("exports");
                if(exports!=null){
                    Set<String> pending=new HashSet<>();
                    for(int i=0;i<exports.length();i++){
                        String path=exports.optString(i);
                        if(path.isEmpty())continue;
                        pending.add(path);
                        if(attempted.add(path))files.execute(()->export(path));
                    }
                    attempted.retainAll(pending);
                }
            }catch(JSONException|RuntimeException e){/* Retry on the next state transition. */}
            if(alive)MAIN.postDelayed(this,600);
        }
    };

    public static void pick(Activity a){
        BridgeService s=active;
        if(s==null||s.staging.get())return;
        Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE,true)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try{a.startActivityForResult(i,PICK);}
        catch(ActivityNotFoundException e){s.notice("未找到系统文件选择器");}
    }
    public static void result(Activity a,int requestCode,int resultCode,Intent data){
        if(requestCode!=PICK ||resultCode!=Activity.RESULT_OK || data==null)return;
        BridgeService s=active;
        if(s==null||!s.alive)return;
        LinkedHashSet<Uri> selection=new LinkedHashSet<>();
        ClipData many=data.getClipData();
        if(many!=null){
            if(many.getItemCount()>64){s.notice("每次最多选择 64 个文件");return;}
            for(int j=0;j<many.getItemCount();j++)selection.add(many.getItemAt(j).getUri());
        }else if(data.getData()!=null)selection.add(data.getData());
        for(Uri uri:selection)if(uri==null||!"content".equals(uri.getScheme())){
            s.notice("仅支持系统选择器授权的文件");return;
        }
        if(selection.isEmpty()||!s.staging.compareAndSet(false,true))return;
        s.queueObserved=false;
        long sid=s.renderedSid;
        s.files.execute(()->s.prepare(selection,sid));
    }

    private String nameFor(Uri uri) throws IOException{
        String name=null;
        try(Cursor c=getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){
            if(c!=null&&c.moveToFirst())name=c.getString(0);
        }
        if(name==null||name.isEmpty())name="文件-"+UUID.randomUUID().toString().substring(0,8);
        if(name.equals(".")||name.equals("..")||name.contains("/")||name.contains("\\")
                ||name.contains(":")||name.indexOf(0)>=0||name.getBytes(StandardCharsets.UTF_8).length>240)
            throw new IOException("文件名不受支持");
        return name;
    }

    private void copy(InputStream input,OutputStream output)throws IOException{
        if(input==null||output==null)throw new IOException("无法打开文件");
        byte[] b=new byte[65536];int n;
        while((n=input.read(b))!=-1){
            if(!alive||Thread.currentThread().isInterrupted())throw new InterruptedIOException();
            output.write(b,0,n);
        }
    }

    private void prepare(Set<Uri> uris,long sid){
        Path batch=null;
        try{
            if(!alive)return;
            batch=Files.createTempDirectory(outbox,"batch-");staged.add(batch);
            JSONArray paths=new JSONArray();
            for(Uri uri:uris){
                if(!alive)throw new InterruptedIOException();
                // Each selection gets a separate parent to preserve same-named files.
                Path parent=Files.createDirectory(batch.resolve(Integer.toString(paths.length())));
                Path path=parent.resolve(nameFor(uri));
                if(!path.getParent().equals(parent))throw new IOException("无效目录");
                try(InputStream in=getContentResolver().openInputStream(uri);
                    OutputStream out=Files.newOutputStream(path,StandardOpenOption.CREATE_NEW)){
                    copy(in,out);
                }
                paths.put(path.toString());
            }
            if(!alive||new JSONObject(read()).optLong("sid")!=sid)throw new IOException("会话已更换");
            dispatch(command("stage",sid,0,"",false).put("paths",paths));
            batch=null;
        }catch(IOException|JSONException|RuntimeException e){
            notice("无法准备文件，请检查文件名、读取权限、连接状态和可用空间");
        }finally{
            if(batch!=null)removeBatch(batch);
            staging.set(false);
        }
    }

    private void removeOldStaging(){
        try(DirectoryStream<Path> children=Files.newDirectoryStream(outbox,"batch-*")){
            for(Path batch:children){
                if(!alive)return;
                if(!staged.contains(batch))removeBatch(batch);
            }
        }catch(IOException ignored){}
    }
    private void removeBatch(Path path){
        if(outbox==null||!outbox.equals(path.getParent())||!path.getFileName().toString().matches("batch-[0-9]+")
                ||!Files.isDirectory(path,LinkOption.NOFOLLOW_LINKS))return;
        // NO FOLLOW_LINKS; remove only an immediate batch inside private cache.
        try{
            Files.walkFileTree(path,new SimpleFileVisitor<Path>(){
                @Override public FileVisitResult visitFile(Path p,BasicFileAttributes attrs)throws IOException{
                    Files.deleteIfExists(p);return FileVisitResult.CONTINUE;
                }
                @Override public FileVisitResult postVisitDirectory(Path p,IOException e)throws IOException{
                    if(e!=null)throw e;
                    Files.deleteIfExists(p);return FileVisitResult.CONTINUE;
                }
            });
        }catch(IOException ignored){}
        staged.remove(path);
    }

    private void export(String absolute){
        if(!alive)return;
        try{
            File src=new File(absolute);
            if(!src.isAbsolute() || !src.equals(src.getCanonicalFile()) || !received.equals(src.getParentFile())
                    || !Files.isRegularFile(src.toPath(),LinkOption.NOFOLLOW_LINKS))throw new IOException();
            if(Build.VERSION.SDK_INT>=29)publish(src);
            if(alive)dispatch(command("exported",new JSONObject(read()).optLong("sid"),0,absolute,true));
        }catch(IOException|RuntimeException|JSONException e){
            notice("无法发布到下载目录。文件保留在应用专属下载目录，请检查空间。");
        }
    }
    private void publish(File src)throws IOException{
        ContentResolver cr=getContentResolver();
        ContentValues meta=new ContentValues();
        meta.put(MediaStore.MediaColumns.DISPLAY_NAME,src.getName());
        meta.put(MediaStore.MediaColumns.MIME_TYPE,"application/octet-stream");
        meta.put(MediaStore.MediaColumns.RELATIVE_PATH,Environment.DIRECTORY_DOWNLOADS+"/Linkloom");
        meta.put(MediaStore.MediaColumns.IS_PENDING,1);
        Uri item=cr.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI,meta);
        if(item==null)throw new IOException("无法创建下载项");
        try{
            try(InputStream input=new FileInputStream(src);OutputStream output=cr.openOutputStream(item,"w")){
                copy(input,output);
            }
            if(!alive)throw new InterruptedIOException();
            meta.clear();meta.put(MediaStore.MediaColumns.IS_PENDING,0);
            if(cr.update(item,meta,null,null)!=1)throw new IOException("无法发布文件");
        }catch(IOException|RuntimeException e){
            // Cleanup is limited to the newly allocated pending row, never the original.
            try{cr.delete(item,null,null);}catch(RuntimeException ignored){}
            throw e;
        }
    }
}
