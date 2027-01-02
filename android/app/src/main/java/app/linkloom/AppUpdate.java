package app.linkloom;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.widget.TextView;
import android.widget.Toast;
import java.io.File;
import java.util.Arrays;
import java.util.HashSet;
import org.json.JSONObject;

final class AppUpdate {
    private static native String nativeCheck();
    private static native boolean nativeDownload(String path);
    private static boolean checked, working, cached;
    private static String latest="";
    private final Activity activity;
    private final TextView button;
    private final java.util.function.BooleanSupplier idle;
    private boolean requestedPermission;
    AppUpdate(Activity activity,TextView button,java.util.function.BooleanSupplier idle){
        this.activity=activity;this.button=button;this.idle=idle;
    }
    private void refresh(){
        if(activity.isDestroyed()||activity.isFinishing())return;
        button.setText(working?"正在处理更新…":latest.isEmpty()?"检查更新":"下载并安装 "+latest);
        button.setEnabled(!working);
    }
    void resume(){
        refresh();
        if(requestedPermission){
            requestedPermission=false;
            if(activity.getPackageManager().canRequestPackageInstalls())install();
        }
        if(!checked&&!working)check(false);
    }
    void click(){
        if(working)return;
        if(latest.isEmpty()){check(true);return;}
        if(!idle.getAsBoolean()){toast("请先结束连接和传输再安装更新");return;}
        if(cached){install();return;}
        working=true;refresh();
        File apk=new File(activity.getCacheDir(),UpdateProvider.APK);
        new Thread(()->{
            boolean ok;
            try{ok=nativeDownload(apk.getAbsolutePath());}catch(RuntimeException|LinkageError e){ok=false;}
            final boolean done=ok;
            activity.runOnUiThread(()->{
                working=false;
                cached=done;
                refresh();
                if(activity.isDestroyed()||activity.isFinishing())return;
                if(done&&activity.hasWindowFocus()&&idle.getAsBoolean())install();
                else if(done)toast("安装包已下载，可返回应用安装");
                else toast("下载安装包失败或校验不通过，请重试");
            });
        },"aislope-download").start();
    }
    private void check(boolean interactive){
        checked=true;working=true;refresh();
        new Thread(()->{
            String version=null;
            try{
                System.loadLibrary("linkloom");
                JSONObject report=new JSONObject(nativeCheck());
                JSONObject next=report.optJSONObject("next");
                version=next==null?"":next.optString("version");
            }catch(Exception|LinkageError ignored){}
            String result=version;
            activity.runOnUiThread(()->{
                working=false;
                if(result!=null){cached=cached&&latest.equals(result);latest=result;}
                refresh();
                if(!activity.isDestroyed()&&!activity.isFinishing()&&interactive)
                    toast(result==null?"无法连接 GitHub，请稍后重试":result.isEmpty()?"暂无可安装的新版本":"发现新版 "+result);
            });
        },"aislope-update").start();
    }
    @SuppressWarnings("deprecation")
    private boolean validPackage(File file){
        try{
            if(!file.isFile())return false;
            PackageManager pm=activity.getPackageManager();
            final int flags=Build.VERSION.SDK_INT>=28?PackageManager.GET_SIGNING_CERTIFICATES:PackageManager.GET_SIGNATURES;
            PackageInfo installed=pm.getPackageInfo(activity.getPackageName(),flags);
            PackageInfo next=pm.getPackageArchiveInfo(file.getAbsolutePath(),flags);
            if(next==null||!installed.packageName.equals(next.packageName))return false;
            if(Build.VERSION.SDK_INT>=28){
                return next.getLongVersionCode()>installed.getLongVersionCode()
                    &&next.signingInfo!=null&&installed.signingInfo!=null
                    &&same(next.signingInfo.getApkContentsSigners(),installed.signingInfo.getApkContentsSigners());
            }
            return next.versionCode>installed.versionCode&&same(next.signatures,installed.signatures);
        }catch(Exception e){return false;}
    }
    private boolean same(Signature[] a,Signature[] b){
        return a!=null&&b!=null&&a.length>0&&a.length==b.length
            &&new HashSet<>(Arrays.asList(a)).equals(new HashSet<>(Arrays.asList(b)));
    }
    private void install(){
        if(!idle.getAsBoolean()){toast("请先结束连接和传输");return;}
        File apk=new File(activity.getCacheDir(),UpdateProvider.APK);
        if(!cached||!validPackage(apk)){
            cached=false;toast("签名不符、版本不更新或安装包无效");return;
        }
        if(!activity.getPackageManager().canRequestPackageInstalls()){
            new AlertDialog.Builder(activity).setTitle("允许安装更新")
                .setMessage("请在 Android 设置中允许 AISlope 安装此更新，再返回应用。")
                .setNegativeButton("稍后",null).setPositiveButton("去设置",(d,w)->{
                    try{
                        requestedPermission=true;
                        activity.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:"+activity.getPackageName())));
                    }catch(RuntimeException e){requestedPermission=false;toast("无法打开安装许可设置");}
                }).show();
            return;
        }
        try{
            Intent intent=new Intent(Intent.ACTION_VIEW).setDataAndType(UpdateProvider.URI,UpdateProvider.MIME)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            activity.startActivity(intent);
        }catch(RuntimeException e){toast("无法打开 Android 安装程序");}
    }
    private void toast(String text){Toast.makeText(activity,text,Toast.LENGTH_SHORT).show();}
}
