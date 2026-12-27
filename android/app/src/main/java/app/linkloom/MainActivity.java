package app.linkloom;

import android.Manifest;
import android.animation.ObjectAnimator;
import android.animation.PropertyValuesHolder;
import android.animation.StateListAnimator;
import android.animation.ValueAnimator;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.*;
import android.graphics.drawable.*;
import android.os.*;
import android.text.InputType;
import android.text.TextUtils;
import android.view.*;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;
import org.json.JSONArray;
import org.json.JSONObject;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

/** Outbound Windows input comes only from deliberate gestures on the foreground remote page. */
public final class MainActivity extends Activity {
    private static final int RED=0xffad352f;
    private int BG,SURFACE,INK,SUB,SEA,MINT,LINE,ON_SEA;
    private Palette palette;
    private boolean calm;
    private int themeIndex;
    private TextView appearance;
    private static final android.view.animation.Interpolator EASE=
            new android.view.animation.PathInterpolator(.20f,.76f,.24f,1f);
    private static final int FULL=-1, WRAP=-2;
    private static final String[] TABS={"设备","互传","遥控","教程"};
    private final Handler handler=new Handler(Looper.getMainLooper());
    private final ScrollView[] panes=new ScrollView[4];
    private final TextView[] tabs=new TextView[4];
    private final Runnable tick=new Runnable(){
        @Override public void run(){
            if(!foreground || closing) return;
            refresh();
            handler.postDelayed(this,230);
        }
    };
    private LinearLayout root, nearby, controls, keyboard, clipCard, top, nav, theater, displaySlot;
    private FrameLayout body;
    private AlertDialog accountDialog;
    private TextView accountStatus, accountAction, accountCheck, udpStatus, udpAction, udpOff;
    private TextView encrypt, pill, local, address, heroTitle, heroNote, warnings, connectedActions,
            deviceAction, queue, clear, pick, send, upload, download, history, endUpload, endDownload,
            clipLabel, clipAction, received, copyIn, fromPhone, sendText, remoteHint, request, mode, shift;
    private ProgressBar upBar, downBar;
    private EditText ip, text, relayServer, relaySecret, relayRoom, relayPin;
    private LinearLayout relayPanel;
    private TextView relayToggle, deviceId, invitation;
    private TextView viewMode, padMode, touchHint, expandButton, hostStop, hostAccess, largeTitle;
    private DesktopSurface desktop;
    private boolean showVideo=true, expanded;
    private Trackpad pad;
    private JSONObject model=new JSONObject(), link=new JSONObject(), clip=new JSONObject();
    private int page, controlId, requestSid=-1, seenSid=-1, lastNote=-1, lastClipSerial=-1;
    private boolean foreground, closing, shiftNext;
    private long awaitingRemote;
    private String nearbyKey="", modalKey="", lastSnapshot="";
    private AlertDialog prompt;
    private Toast lastToast;

    private boolean motion(){return !calm&&ValueAnimator.areAnimatorsEnabled();}
    private void pressFeedback(View v){
        if(!motion())return;
        StateListAnimator states=new StateListAnimator();
        for(int n=0;n<2;n++){
            float scale=n==0?.965f:1f;
            ObjectAnimator anim=ObjectAnimator.ofPropertyValuesHolder(v,
                    PropertyValuesHolder.ofFloat(View.SCALE_X,scale),
                    PropertyValuesHolder.ofFloat(View.SCALE_Y,scale));
            anim.setInterpolator(EASE);anim.setDuration(n==0?95:215);
            states.addState(n==0?new int[]{android.R.attr.state_pressed}:new int[]{},anim);
        }
        v.setStateListAnimator(states);
    }
    private void enter(View v,int dx,int dy){
        v.animate().cancel();
        if(!motion()){v.setTranslationX(0);v.setTranslationY(0);v.setAlpha(1);return;}
        v.setTranslationX(dp(dx));v.setTranslationY(dp(dy));v.setAlpha(.45f);
        v.animate().alpha(1).translationX(0).translationY(0).setDuration(275)
                .setInterpolator(EASE).start();
    }
    private void loadStyle(){
        themeIndex=getPreferences(MODE_PRIVATE).getInt("palette",0);
        if(themeIndex<0||themeIndex>=Palette.ALL.length)themeIndex=0;
        calm=getPreferences(MODE_PRIVATE).getBoolean("calm",false);
        palette=Palette.ALL[themeIndex];
        BG=palette.bg;SURFACE=palette.surface;INK=palette.ink;SUB=palette.sub;
        SEA=palette.accent;MINT=palette.soft;LINE=palette.edge;ON_SEA=palette.onAccent();
        if(palette.dark)setTheme(android.R.style.Theme_Material_NoActionBar);
    }
    private void appearanceDialog(){
        if(model.optJSONObject("sharing")!=null||!modalKey.isEmpty())return;
        ScrollView sc=new ScrollView(this);
        LinearLayout choices=stack(false);sc.addView(choices);
        choices.setPadding(dp(18),dp(6),dp(18),dp(16));
        int[] pending={themeIndex};
        View[] tiles=new View[Palette.ALL.length];
        Runnable mark=()->{
            for(int k=0;k<tiles.length;k++){
                boolean selected=k==pending[0];
                Palette choice=Palette.ALL[k];
                tiles[k].setBackground(panel(choice.bg,16,selected?SEA:LINE));
                tiles[k].setSelected(selected);
                TextView name=(TextView)((LinearLayout)tiles[k]).getChildAt(1);
                name.setText((selected?"✓  ":"")+choice.name);
            }
        };
        LinearLayout pair=null;
        for(int k=0;k<tiles.length;k++){
            final int index=k;
            Palette c=Palette.ALL[k];
            if(k%2==0)pair=row(choices,10);
            LinearLayout tile=stack(false);tiles[k]=tile;
            tile.setGravity(Gravity.CENTER);tile.setPadding(dp(9),dp(9),dp(9),dp(9));
            LinearLayout strip=row(tile,0);
            for(int color:new int[]{c.accent,c.art,c.soft,c.surface}){
                View swatch=new View(this);swatch.setBackground(panel(color,7,c.edge));
                LinearLayout.LayoutParams p=equal(26);p.leftMargin=p.rightMargin=dp(1);
                strip.addView(swatch,p);
            }
            TextView name=label(tile,c.name,14,c.ink,7);name.setGravity(Gravity.CENTER);
            tile.setOnClickListener(v->{pending[0]=index;mark.run();});tile.setFocusable(true);
            pressFeedback(tile);
            LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(0,WRAP,1);
            if(k%2!=0)p.leftMargin=dp(9);
            pair.addView(tile,p);
        }
        mark.run();
        CheckBox reduce=new CheckBox(this);reduce.setText("减少动态效果");
        reduce.setChecked(calm);reduce.setTextColor(INK);add(choices,reduce,12);
        line(choices,"同时遵循系统动画设置。更换主题会清空未发送的输入框。",5);
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle("外观与动效").setView(sc)
                .setNegativeButton("取消",null).setPositiveButton("应用",(d,b)->{
                    if(!foreground||model.optJSONObject("sharing")!=null||!modalKey.isEmpty())return;
                    if(themeIndex==pending[0]&&calm==reduce.isChecked())return;
                    getPreferences(MODE_PRIVATE).edit().putInt("palette",pending[0])
                            .putBoolean("calm",reduce.isChecked()).apply();
                    recreate();
                }).show();
        enter(choices,0,8);
    }

    private int dp(float v){return Math.round(v*getResources().getDisplayMetrics().density);}
    private LinearLayout.LayoutParams lp(int w,int h){return new LinearLayout.LayoutParams(w,h);}
    private LinearLayout.LayoutParams equal(int h){return new LinearLayout.LayoutParams(0,dp(h),1);}
    private GradientDrawable panel(int color,int radius,int edge){
        GradientDrawable d=new GradientDrawable();
        d.setColor(color); d.setCornerRadius(dp(radius));
        if(edge!=0)d.setStroke(dp(1),edge);
        return d;
    }
    private LinearLayout stack(boolean horizontal){
        LinearLayout l=new LinearLayout(this);
        l.setOrientation(horizontal?LinearLayout.HORIZONTAL:LinearLayout.VERTICAL);
        if(horizontal) l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }
    private LinearLayout row(LinearLayout parent,int gap){
        LinearLayout l=stack(true);add(parent,l,gap);return l;
    }
    private void add(LinearLayout parent, View v, int gap){
        LinearLayout.LayoutParams p=lp(FULL,WRAP);p.topMargin=dp(gap);parent.addView(v,p);
    }
    private LinearLayout card(LinearLayout parent){
        LinearLayout l=stack(false);l.setBackground(panel(SURFACE,19,LINE));
        l.setPadding(dp(16),dp(16),dp(16),dp(16));add(parent,l,12);return l;
    }
    private TextView title(String value,int size,int color,boolean bold){
        TextView v=new TextView(this);
        v.setText(value);v.setTextColor(color);v.setTextSize(size);
        v.setIncludeFontPadding(false);v.setLineSpacing(dp(3),1);
        if(bold)v.setTypeface(Typeface.DEFAULT_BOLD);
        return v;
    }
    private TextView label(LinearLayout p,String value,int size,int color,int gap){
        TextView v=title(value,size,color,size>=16);add(p,v,gap);return v;
    }
    private TextView line(LinearLayout p,String value,int gap){return label(p,value,14,SUB,gap);}
    private TextView heading(LinearLayout p,String s){return label(p,s,17,INK,0);}
    private TextView button(String value,boolean primary,Runnable onTap) {
        TextView b=title(value,14,primary?ON_SEA:SEA,true);
        b.setGravity(Gravity.CENTER);b.setMinHeight(dp(46));
        b.setPadding(dp(6),dp(6),dp(6),dp(6));
        GradientDrawable base=panel(primary?SEA:MINT,12,0);
        b.setBackground(motion()?new RippleDrawable(android.content.res.ColorStateList.valueOf(
                (primary?ON_SEA:SEA)&0xffffff|0x29000000),base,null):base);
        pressFeedback(b);
        b.setOnClickListener(v->onTap.run());b.setFocusable(true);
        return b;
    }
    private TextView action(LinearLayout p,String s,boolean primary,Runnable callback){
        TextView v=button(s,primary,callback);add(p,v,12);return v;
    }
    private TextView cell(LinearLayout row,String s,boolean primary,Runnable callback){
        TextView v=button(s,primary,callback);
        LinearLayout.LayoutParams p=equal(46);if(row.getChildCount()>0)p.leftMargin=dp(8);
        row.addView(v,p);return v;
    }
    private EditText field(LinearLayout p,String hint,boolean multi){
        EditText v=new EditText(this);
        v.setTextColor(INK);v.setTextSize(15);v.setHintTextColor(SUB);
        v.setHint(hint);v.setBackground(panel(BG,12,LINE));
        v.setMinHeight(dp(48));v.setPadding(dp(12),dp(11),dp(12),dp(11));
        if(multi){v.setMinLines(2);v.setMaxLines(5);v.setGravity(Gravity.TOP);}
        else v.setSingleLine();
        v.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        v.setSaveEnabled(false);
        add(p,v,10);return v;
    }
    private void show(View v, boolean on){
        int value=on?View.VISIBLE:View.GONE;
        if(v.getVisibility()!=value){
            v.setVisibility(value);
            if(on&&foreground&&(v==relayPanel||v==keyboard||v==controls||v==invitation))enter(v,0,10);
        }
    }
    private void enable(View v,boolean on){
        v.setEnabled(on);v.setAlpha(on?1f:.45f);
    }
    private void set(TextView v,String value){
        if(!TextUtils.equals(v.getText(),value))v.setText(value);
    }
    private void toast(String s){
        if(s.isEmpty())return;
        if(lastToast!=null) lastToast.cancel();
        lastToast=Toast.makeText(this,s,Toast.LENGTH_SHORT);lastToast.show();
    }
    private static JSONObject obj(JSONObject root,String name){
        JSONObject o=root.optJSONObject(name);return o==null?new JSONObject():o;
    }
    private static JSONArray arr(JSONObject root,String name){
        JSONArray a=root.optJSONArray(name);return a==null?new JSONArray():a;
    }
    private static String bytes(long n){
        double z=n;int unit=0;
        while(z>=1024&&unit<5){z/=1024;unit++;}
        return String.format(Locale.ROOT,unit==0||z>=100?"%.0f %s":"%.1f %s",z,
                new String[]{"B","KB","MB","GB","TB","PB"}[unit]);
    }
    private static String brief(JSONArray a,int count){
        StringBuilder s=new StringBuilder();
        for(int k=0;k<a.length()&&k<count;k++){
            JSONObject f=a.optJSONObject(k);if(f==null)continue;
            if(k>0)s.append('\n');
            s.append(f.optString("name")).append("  ·  ").append(bytes(f.optLong("size")));
        }
        if(a.length()>count)s.append("\n另有 ").append(a.length()-count).append(" 项");
        return s.toString();
    }
    private String phase(){return link.optString("phase");}
    private boolean ready(){return "ready".equals(phase());}
    private void emit(String op,int id,String value,boolean ok){
        if(foreground&&!closing) BridgeService.send(op,id,value,ok);
    }
    private void emit(String op){emit(op,0,"",false);}
    private LinearLayout page(int index) {
        ScrollView sc=new ScrollView(this);
        sc.setVerticalScrollBarEnabled(false);sc.setFillViewport(true);
        LinearLayout l=stack(false);l.setPadding(dp(16),dp(3),dp(16),dp(22));
        sc.addView(l,new ScrollView.LayoutParams(FULL,WRAP));
        panes[index]=sc;body.addView(sc,new FrameLayout.LayoutParams(FULL,FULL));
        return l;
    }

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        loadStyle();
        if(Build.VERSION.SDK_INT>=30)getWindow().setDecorFitsSystemWindows(false);
        else getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                |View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN|(palette.dark?0:View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR));
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(SURFACE);
        if(Build.VERSION.SDK_INT>=30){
            int light=WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS|WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if(getWindow().getInsetsController()!=null)
                getWindow().getInsetsController().setSystemBarsAppearance(palette.dark?0:light,light);
        }else if(!palette.dark)getWindow().getDecorView().setSystemUiVisibility(getWindow().getDecorView().getSystemUiVisibility()
                |View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        root=stack(false);root.setBackgroundColor(BG);
        root.setOnApplyWindowInsetsListener((v,w)->{
            if(Build.VERSION.SDK_INT>=30){
                Insets i=w.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout()|WindowInsets.Type.ime());
                v.setPadding(i.left,i.top,i.right,i.bottom);
            }else v.setPadding(w.getSystemWindowInsetLeft(),w.getSystemWindowInsetTop(),w.getSystemWindowInsetRight(),0);
            return w;
        });
        top=row(root,0);
        top.setPadding(dp(12),dp(11),dp(16),dp(8));
        top.addView(new IslandArt(this,IslandArt.BRAND,palette),lp(dp(47),dp(34)));
        TextView brand=title("连屿  Linkloom",18,INK,true);
        brand.setSingleLine();brand.setEllipsize(TextUtils.TruncateAt.END);
        top.addView(brand,new LinearLayout.LayoutParams(0,WRAP,1));
        appearance=title("外观",14,SEA,true);
        appearance.setGravity(Gravity.CENTER);appearance.setContentDescription("外观与动效 · "+palette.name);
        appearance.setOnClickListener(v->appearanceDialog());pressFeedback(appearance);
        appearance.setFocusable(true);top.addView(appearance,lp(dp(54),dp(46)));
        pill=title("未连接",12,SEA,true);pill.setPadding(dp(11),dp(6),dp(11),dp(6));
        pill.setBackground(panel(MINT,16,0));pill.setOnClickListener(v->select(0));top.addView(pill);
        hostStop=button("正在投屏 · 立即停止",true,this::stopHost);
        hostStop.setBackground(panel(RED,0,0));hostStop.setTextColor(Color.WHITE);
        add(root,hostStop,0);show(hostStop,false);
        body=new FrameLayout(this);root.addView(body,new LinearLayout.LayoutParams(FULL,0,1));
        devicePage(page(0));filesPage(page(1));remotePage(page(2));guidePage(page(3));
        nav=row(root,0);nav.setBackgroundColor(SURFACE);
        nav.setPadding(dp(10),dp(8),dp(10),dp(8));
        for(int k=0;k<4;k++){
            int i=k;TextView t=tabs[k]=title(TABS[k],15,SUB,true);
            t.setOnClickListener(v->select(i));t.setGravity(Gravity.CENTER);t.setFocusable(true);
            pressFeedback(t);nav.addView(t,equal(48));
        }
        theater=stack(false);theater.setBackgroundColor(0xff0a1f26);
        root.addView(theater,new LinearLayout.LayoutParams(FULL,0,1));show(theater,false);
        LinearLayout toolbar=row(theater,0);toolbar.setPadding(dp(8),dp(4),dp(8),dp(4));
        largeTitle=title("",14,Color.WHITE,true);largeTitle.setSingleLine();largeTitle.setEllipsize(TextUtils.TruncateAt.END);
        toolbar.addView(largeTitle,new LinearLayout.LayoutParams(0,WRAP,1));
        toolbar.addView(button("还原",false,()->expand(false)),lp(dp(68),dp(44)));
        TextView leave=button("停止",true,this::stopRemote);leave.setBackground(panel(RED,12,0));
        leave.setTextColor(Color.WHITE);
        LinearLayout.LayoutParams end=lp(dp(68),dp(44));end.leftMargin=dp(8);toolbar.addView(leave,end);
        showVideo=saved==null||saved.getBoolean("video",true);
        setContentView(root);root.requestApplyInsets();
        select(saved==null?0:Math.min(3,Math.max(0,saved.getInt("page"))));
        render();
        if(Build.VERSION.SDK_INT>=33)
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,this::back);
        BridgeService.launch(this);
        if(Build.VERSION.SDK_INT>=33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)!=PackageManager.PERMISSION_GRANTED
                && !getPreferences(MODE_PRIVATE).getBoolean("asked",false)){
            getPreferences(MODE_PRIVATE).edit().putBoolean("asked",true).apply();
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS},801);
        }
    }

    private void select(int i){
        if(page==2 && i!=2)stopRemote();
        if(root.getWindowToken()!=null) getSystemService(InputMethodManager.class).hideSoftInputFromWindow(root.getWindowToken(),0);
        if(getCurrentFocus()!=null)getCurrentFocus().clearFocus();
        int previous=page;page=i;
        for(int k=0;k<4;k++){
            show(panes[k],k==i);tabs[k].setSelected(k==i);
            tabs[k].setBackground(panel(k==i?MINT:SURFACE,14,0));
            tabs[k].setTextColor(k==i?SEA:SUB);
        }
        if(!foreground)enter(panes[i],0,12);
        else if(previous!=i)enter(panes[i],Integer.signum(i-previous)*24,3);
        if(i==1 && clipCard!=null) refreshClipboard();
        if(i==2)renderRemote();
    }
    private void back(){
        if(expanded){expand(false);return;}
        if(page!=0){select(0);return;}
        moveTaskToBack(true);
    }
    @Override public void onBackPressed(){back();}
    @Override protected void onSaveInstanceState(Bundle out){
        out.putInt("page",page);out.putBoolean("video",showVideo);super.onSaveInstanceState(out);
    }
    @Override protected void onResume(){
        super.onResume();
        set(hostAccess,PhoneHost.canControl(this)?"远程触控服务：已开启":"远程触控设置");
        if(!closing&&BridgeService.stopped()){
            model=new JSONObject();link=new JSONObject();clip=new JSONObject();seenSid=-1;
            text.setText("");render();BridgeService.launch(this);
        }
        foreground=true;lastSnapshot="";handler.post(tick);
    }
    @Override protected void onPause(){
        stopRemote();foreground=false;handler.removeCallbacks(tick);
        clearCredentials();
        // Re-read any still-valid invitation from the service on resume.
        lastSnapshot="";link.remove("invite");
        set(invitation,"");show(invitation,false);
        if(accountDialog!=null)accountDialog.dismiss();
        dismissPrompt();super.onPause();
    }
    @Override protected void onActivityResult(int req,int result,Intent data){
        super.onActivityResult(req,result,data);
        if(!PhoneHost.onResult(this,req,result,data))BridgeService.result(this,req,result,data);
    }
    @Override protected void onDestroy(){
        if(desktop!=null)desktop.close();
        super.onDestroy();
    }
    @Override public void onWindowFocusChanged(boolean focus){
        super.onWindowFocusChanged(focus);
        if(!focus&&controlId>0){
            pad.reset();desktop.resetTouch();setShift(false);
            BridgeService.send("event",controlId,"\"release\"",true);
        }
    }

    private void devicePage(LinearLayout p){
        LinearLayout banner=row(p,6);
        GradientDrawable wash=new GradientDrawable(GradientDrawable.Orientation.TL_BR,
                new int[]{MINT,SURFACE});wash.setCornerRadius(dp(21));
        wash.setStroke(dp(1),LINE);banner.setBackground(wash);
        banner.setPadding(dp(17),dp(18),dp(10),dp(18));
        LinearLayout hero=stack(false);
        banner.addView(hero,new LinearLayout.LayoutParams(0,WRAP,1));
        local=label(hero,"本机",13,SEA,0);
        heroTitle=label(hero,"寻找附近的电脑",20,INK,8);
        heroNote=line(hero,"同一 Wi-Fi 下打开两端连屿",7);
        deviceId=label(hero,"",13,SEA,6);
        deviceId.setTypeface(Typeface.MONOSPACE,Typeface.BOLD);
        deviceId.setTextIsSelectable(true);
        banner.addView(new IslandArt(this,IslandArt.PAIR,palette),lp(dp(105),dp(96)));
        warnings=label(p,"",13,palette.dark?0xffffaaa2:RED,10);
        LinearLayout status=card(p);
        connectedActions=heading(status,"附近的设备");
        invitation=label(status,"",16,SEA,10);
        invitation.setBackground(panel(MINT,13,0));
        invitation.setPadding(dp(14),dp(12),dp(14),dp(12));
        invitation.setSaveEnabled(false);
        invitation.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        show(invitation,false);
        nearby=stack(false);add(status,nearby,0);
        deviceAction=action(status,"断开连接",false,()->{stopHost();emit("quit");});
        LinearLayout manual=card(p);
        heading(manual,"手动连接");
        address=line(manual,"",6);address.setTextIsSelectable(true);
        ip=field(manual,"输入电脑的 IPv4 地址",false);
        ip.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        ip.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_GO);
        ip.setOnEditorActionListener((v,action,event)->{dial(ip.getText().toString());return true;});
        action(manual,"连接电脑",true,()->dial(ip.getText().toString()));
        relayToggle=action(manual,"使用自建中继",false,()->{
            boolean open=relayPanel.getVisibility()!=View.VISIBLE;
            show(relayPanel,open);
            set(relayToggle,open?"收起中继设置":"使用自建中继");
            if(!open)clearCredentials();
        });
        relayPanel=stack(false);add(manual,relayPanel,0);show(relayPanel,false);
        line(relayPanel,"双方填写同一台自建服务器与实例密钥。中继始终加密，密钥和临时密码不落盘。",9);
        relayServer=field(relayPanel,"服务器地址，如 host:47831",false);
        relayServer.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        relaySecret=field(relayPanel,"32 位十六进制密钥",false);
        relaySecret.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
        relaySecret.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        label(relayPanel,"通过设备 ID 连接",16,INK,16);
        line(relayPanel,"被连接方点「发出邀请」，把设备 ID 和一次性密码私下告知另一端。在对方设备输入以下两项后点「连接 ID」。",6);
        relayRoom=field(relayPanel,"对方 9 位设备 ID",false);
        relayRoom.setInputType(InputType.TYPE_CLASS_NUMBER);
        relayPin=field(relayPanel,"对方 8 位一次性密码",false);
        relayPin.setInputType(InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        relayPin.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        LinearLayout invites=row(relayPanel,10);
        cell(invites,"发出邀请",false,()->relay(false,true));
        cell(invites,"连接 ID",true,()->relay(true,true));
        label(relayPanel,"传统中继 · 不使用 ID",15,INK,17);
        LinearLayout relayActions=row(relayPanel,10);
        cell(relayActions,"等待连接",false,()->relay(false,false));
        cell(relayActions,"发起连接",true,()->relay(true,false));
        heading(relayPanel,"UDP 直连尝试");
        udpStatus=line(relayPanel,"默认关闭。双端配置 STUN 并确认中继配对后才尝试。",6);
        udpAction=action(relayPanel,"配置 STUN",false,this::configureUdp);
        udpOff=action(relayPanel,"关闭 UDP 直连尝试",false,()->emit("udpStun"));show(udpOff,false);
        LinearLayout protection=card(p);
        heading(protection,"文件传输保护");
        line(protection,"需与电脑端设置一致。关闭时文件内容明文传输，仅限可信网络。键鼠和剪贴板文字始终加密。",6);
        encrypt=action(protection,"直连文件加密",false,()->emit("encrypt",0,"",!obj(model,"config").optBoolean("encrypted")));
        LinearLayout account=card(p);
        heading(account,"自建账号");
        accountStatus=line(account,"登录可选，不改变设备连接权限。",6);
        accountAction=action(account,"登录账号",false,this::account);
        accountCheck=action(account,"验证登录",false,()->emit("accountRefresh"));show(accountCheck,false);
        LinearLayout foot=row(p,12);
        cell(foot,"添加桌面小组件",false,()->BridgeService.pin(this));
        cell(foot,"连接教程",false,()->select(3));
        TextView exit=action(p,"退出连屿",false,()->new AlertDialog.Builder(this)
                .setTitle("退出连屿？").setMessage("当前传输会中断。若想留在后台，请使用返回键。")
                .setNegativeButton("取消",null).setPositiveButton("退出",(d,w)->{
                    stopRemote();stopHost();closing=true;BridgeService.stop(this);finishAndRemoveTask();
                }).show());
        exit.setTextColor(SUB);exit.setBackgroundColor(BG);
    }
    private void configureUdp(){
        if(!foreground||closing||!phase().isEmpty())return;
        LinearLayout form=stack(false);form.setPadding(dp(22),dp(5),dp(22),dp(10));
        line(form,"请只用获准使用的 STUN 服务。它会看到公网地址。两端核对后才尝试直连，失败时保留中继。仅本次运行有效。",6);
        EditText endpoint=field(form,"STUN 公网 IPv4:端口",false);
        endpoint.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        if(!model.isNull("udp_stun"))endpoint.setText(model.optString("udp_stun"));
        AlertDialog d=new AlertDialog.Builder(this).setTitle("配置 UDP 直连尝试").setView(form)
                .setNegativeButton("取消",null).setPositiveButton("启用",null).show();
        d.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!foreground||!phase().isEmpty()){d.dismiss();return;}
            String address=endpoint.getText().toString().trim();
            if(!address.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}:[0-9]{1,5}")){endpoint.setError("请填写公网 IPv4:端口");return;}
            emit("udpStun",0,address,false);d.dismiss();
        });
    }
    private void account(){
        if(!foreground||closing||obj(model,"account").optBoolean("busy"))return;
        if(!obj(model,"account").optString("user").isEmpty()){emit("accountLogout");return;}
        if(!phase().isEmpty()||accountDialog!=null)return;
        LinearLayout form=stack(false);form.setPadding(dp(22),dp(5),dp(22),dp(10));
        line(form,"请使用管理员提供的可信 HTTPS 账号服务。登录不代表允许远控。",6);
        EditText host=field(form,"HTTPS 服务器地址",false);
        host.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        EditText username=field(form,"用户名",false);
        EditText secret=field(form,"密码",false);
        secret.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
        secret.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        secret.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        secret.setSaveEnabled(false);
        accountDialog=new AlertDialog.Builder(this).setTitle("登录自建账号").setView(form)
                .setNegativeButton("取消",null).setPositiveButton("登录",null).create();
        android.view.Window w=accountDialog.getWindow();
        if(w!=null)w.addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);
        accountDialog.setOnDismissListener(d->{secret.getText().clear();accountDialog=null;});
        accountDialog.show();
        accountDialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!foreground||!phase().isEmpty()){if(accountDialog!=null)accountDialog.dismiss();return;}
            String url=host.getText().toString().trim(),user=username.getText().toString().trim();
            if(!url.startsWith("https://")){host.setError("请填写 HTTPS 地址");return;}
            if(user.isEmpty()){username.setError("请填写用户名");return;}
            if(secret.length()==0){secret.setError("请填写密码");return;}
            BridgeService.signIn(url,user,secret.getText().toString());
            accountDialog.dismiss();
        });
    }
    private void dial(String addr){
        if(!phase().isEmpty()){toast("请先断开当前连接");return;}
        String ip=addr.trim();
        if(!ip.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}")){toast("请输入电脑的 IPv4 地址");return;}
        emit("dial",0,ip,false);
    }
    private void clearCredentials(){
        relaySecret.getText().clear();
        relayPin.getText().clear();
    }
    private void relay(boolean dial,boolean byId){
        if(!foreground||closing)return;
        if(!phase().isEmpty()){toast("请先断开当前连接");return;}
        String server=relayServer.getText().toString().trim();
        if(!server.matches("\\S+:[0-9]{1,5}")||server.length()>255){
            toast("请填写中继地址和端口，例如 host:47831");return;
        }
        String secret=relaySecret.getText().toString().trim();
        if(!secret.matches("[0-9a-fA-F]{32}")){
            toast("请输入 32 位十六进制中继密钥");return;
        }
        String room=relayRoom.getText().toString().trim(),pin=relayPin.getText().toString();
        if(dial&&byId){
            if(!room.matches("[1-9][0-9]{8}")||!pin.matches("[0-9]{8}")){
                toast("请输入对方 9 位设备 ID 和 8 位一次性密码");return;
            }
            if(room.equals(model.optString("device_id"))){toast("请输入另一台设备的 ID");return;}
        }
        clearCredentials();
        if(byId)BridgeService.invite(server,secret,dial,room,pin);
        else BridgeService.relay(server,secret,dial);
        select(0);if(motion())panes[0].smoothScrollTo(0,0);else panes[0].scrollTo(0,0);
    }

    private ProgressBar bar(LinearLayout p){
        ProgressBar b=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
        b.setMax(1000);b.setProgressTintList(android.content.res.ColorStateList.valueOf(SEA));add(p,b,6);return b;
    }
    private void cancel(String job){
        JSONObject j=model.optJSONObject(job);if(j!=null)emit("cancel",j.optInt("id"),"",false);
    }
    private void filesPage(LinearLayout p){
        LinearLayout sendCard=card(p);
        heading(sendCard,"发给电脑");
        queue=line(sendCard,"",8);
        LinearLayout row=row(sendCard,10);
        pick=cell(row,"选择文件",false,()->BridgeService.pick(this));
        send=cell(row,"发送",true,()->emit("send"));
        clear=action(sendCard,"清空待发文件",false,()->emit("clear"));
        upload=line(sendCard,"",8);upBar=bar(sendCard);
        endUpload=action(sendCard,"取消发送",false,()->cancel("outgoing"));
        LinearLayout target=card(p);
        heading(target,"来自电脑");
        download=line(target,"",8);downBar=bar(target);
        endDownload=action(target,"取消接收",false,()->cancel("incoming"));
        line(target,Build.VERSION.SDK_INT>=29?"保存到：下载 / Linkloom":"保存到：连屿的应用专属下载目录",8);
        clipCard=card(p);heading(clipCard,"共享剪贴板");
        clipLabel=line(clipCard,"",6);
        clipAction=action(clipCard,"开启本次共享",false,()->emit("clip",0,"",!clip.optBoolean("local")));
        fromPhone=action(clipCard,"发送手机剪贴板文字",true,this::sendClipboard);
        received=line(clipCard,"",8);received.setMaxLines(4);received.setEllipsize(TextUtils.TruncateAt.END);
        copyIn=action(clipCard,"复制电脑文字",false,this::copyInbox);
        LinearLayout records=card(p);heading(records,"最近传输");
        history=line(records,"",8);
    }

    private void refreshClipboard(){
        boolean enabled=ready()&&clip.optBoolean("enabled"), mine=clip.optBoolean("local");
        set(clipLabel,!ready()?"先连接电脑，双方分别开启共享。":
                enabled?"电脑复制的文字会同步到这里。手机剪贴板仅在你点击发送时读取。":
                mine?"请在电脑上也开启共享。":(clip.optBoolean("remote")?"对方已开启。":"")+"仅本次连接有效。对方复制的内容可能包含敏感信息。");
        enable(clipAction,ready());set(clipAction,mine?"关闭本次共享":"开启本次共享");
        show(fromPhone,enabled);enable(sendText,enabled);
        String inbox=enabled?clip.optString("inbox"):"";
        show(received,!inbox.isEmpty());show(copyIn,!inbox.isEmpty());
        set(received,inbox.isEmpty()?"":"电脑文字\n"+inbox);
    }
    private void copyInbox(){
        String s=clip.optString("inbox");
        if(foreground&&ready()&&clip.optBoolean("enabled")&&!s.isEmpty()){
            getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("连屿",s));
            if(Build.VERSION.SDK_INT<33)toast("已复制到手机");
        }
    }
    private void sendClipboard(){
        if(!foreground || !ready() || !clip.optBoolean("enabled"))return;
        ClipData data=getSystemService(ClipboardManager.class).getPrimaryClip();
        if(data==null||data.getItemCount()==0||data.getItemAt(0).getText()==null){toast("手机剪贴板里没有文字");return;}
        if(data.getDescription().getExtras()!=null &&
                data.getDescription().getExtras().getBoolean("android.content.extra.IS_SENSITIVE",false)){
            toast("已跳过标记为敏感的内容");return;
        }
        submit(data.getItemAt(0).getText().toString());
    }
    private void submit(String s){
        if(s.isEmpty()||s.indexOf(0)>=0||s.getBytes(StandardCharsets.UTF_8).length>16384){
            toast("请输入有效文字，最多 16 KB");return;
        }
        if(!ready()||!clip.optBoolean("enabled")){toast("请先在互传页与电脑端开启剪贴板");return;}
        emit("text",0,s,false);toast("已请求写入电脑剪贴板");
    }
    private boolean controlling(){
        return foreground&&hasWindowFocus()&&page==2&&controlId>0&&requestSid==seenSid&&ready()
                &&(!showVideo||desktop.online());
    }
    private void event(String value){
        if(controlling())emit("event",controlId,value,true);
    }
    private void mouse(String which,boolean down){
        event("{\"mouse\":{\"button\":\""+which+"\",\"down\":"+down+"}}");
    }
    private void tapMouse(String which){mouse(which,true);mouse(which,false);}
    private void key(int vk,boolean down){
        boolean extended=vk>=33&&vk<=46;
        event("{\"key\":{\"vk\":"+vk+",\"down\":"+down+",\"extended\":"+extended+"}}");
    }
    private void press(int vk){key(vk,true);key(vk,false);}
    private void ctrl(int vk){key(162,true);press(vk);key(162,false);}
    private void letter(char c){
        boolean cap=shiftNext;
        if(cap)key(160,true);
        press(c);
        if(cap){key(160,false);setShift(false);}
    }
    private void setShift(boolean value){
        shiftNext=value;if(shift!=null)set(shift,value?"⇧ 已开":"Shift");
    }
    private void expand(boolean full){
        if(expanded==full||full&&(!showVideo||controlId==0))return;
        desktop.resetTouch();
        if(root.getWindowToken()!=null)
            getSystemService(InputMethodManager.class).hideSoftInputFromWindow(root.getWindowToken(),0);
        expanded=full;
        ((ViewGroup)desktop.getParent()).removeView(desktop);
        if(full)theater.addView(desktop,new LinearLayout.LayoutParams(FULL,0,1));
        else displaySlot.addView(desktop,lp(FULL,WRAP));
        show(top,!full);show(body,!full);show(nav,!full);show(theater,full);
    }
    private void clearRemote(){
        controlId=0;requestSid=-1;awaitingRemote=0;
        expand(false);desktop.stop();pad.reset();setShift(false);
        show(keyboard,false);set(mode,"展开键盘");show(controls,false);
    }
    private void stopRemote(){
        // Pausing to answer Android's projection consent must NOT cancel a phone host offer.
        if(requestSid<0&&controlId==0)return;
        JSONObject share=obj(model,"sharing");
        if(requestSid==seenSid&&!"phone".equals(share.optString("side")))
            BridgeService.send("stop",share.optInt("id",controlId),"",false);
        clearRemote();lastSnapshot="";
        set(request,"正在结束…");enable(request,false);
    }
    private void stopHost(){
        JSONObject s=obj(model,"sharing");
        if(!"phone".equals(s.optString("side")))return;
        long id=s.optLong("id");
        if(PhoneHost.active(seenSid,id))PhoneHost.cancel();
        BridgeService.hostStop(seenSid,id);
    }
    private void chooseRemote(boolean video){
        if(requestSid>=0||model.optJSONObject("sharing")!=null)return;
        showVideo=video;renderRemote();
    }
    private void remoteAction(){
        if(!ready()){select(0);return;}
        if(requestSid>=0){stopRemote();return;}
        if(model.optJSONObject("sharing")!=null||link.optBoolean("mobile"))return;
        requestSid=seenSid;
        awaitingRemote=SystemClock.uptimeMillis()+2000;
        emit("request",0,showVideo?"view":"mobile",true);
        renderRemote();
    }
    private void keys(LinearLayout p,String letters){
        LinearLayout l=row(p,5);
        for(char c:letters.toCharArray()){
            TextView t=button(String.valueOf(c),false,()->letter(c));t.setTextSize(14);
            t.setPadding(0,0,0,0);
            LinearLayout.LayoutParams params=equal(43);if(l.getChildCount()>0)params.leftMargin=dp(3);
            l.addView(t,params);
        }
    }
    private void remotePage(LinearLayout p){
        LinearLayout status=card(p);
        heading(status,"遥控 Windows 电脑");
        LinearLayout choices=row(status,12);
        viewMode=cell(choices,"看画面",true,()->chooseRemote(true));
        padMode=cell(choices,"仅键鼠",false,()->chooseRemote(false));
        remoteHint=line(status,"",10);
        request=action(status,"请求远程桌面",true,this::remoteAction);
        controls=stack(false);add(p,controls,0);
        LinearLayout touch=card(controls);
        displaySlot=stack(false);add(touch,displaySlot,0);
        desktop=new DesktopSurface(this,new DesktopSurface.Output(){
            public void point(int x,int y){event("{\"point\":{\"x\":"+x+",\"y\":"+y+"}}");}
            public void left(boolean down){mouse("left",down);}
            public void wheel(int delta){event("{\"wheel\":{\"delta\":"+delta+",\"horizontal\":false}}");}
            public void lost(){
                stopRemote();toast("未收到有效的电脑画面，已停止遥控");
            }
        });
        displaySlot.addView(desktop,lp(FULL,WRAP));
        expandButton=action(touch,"放大画面",false,()->expand(true));
        pad=new Trackpad(this,new Trackpad.Output(){
            public void move(int dx,int dy){event("{\"move\":{\"dx\":"+dx+",\"dy\":"+dy+"}}");}
            public void wheel(int delta){event("{\"wheel\":{\"horizontal\":false,\"delta\":"+delta+"}}");}
            public void left(boolean down){mouse("left",down);}
        });
        pad.setBackground(panel(MINT,15,LINE));pad.setAccent(SEA);
        touch.addView(pad,lp(FULL,dp(198)));
        LinearLayout b=row(touch,8);
        cell(b,"左键",false,()->tapMouse("left"));
        cell(b,"中键",false,()->tapMouse("middle"));
        cell(b,"右键",false,()->tapMouse("right"));
        touchHint=line(touch,"",9);
        LinearLayout shortcuts=row(touch,10);
        cell(shortcuts,"Ctrl+C",false,()->ctrl('C'));
        cell(shortcuts,"Ctrl+V",false,()->ctrl('V'));
        cell(shortcuts,"Ctrl+Z",false,()->ctrl('Z'));
        mode=action(touch,"展开键盘",true,()->{
            boolean open=keyboard.getVisibility()!=View.VISIBLE;
            show(keyboard,open);set(mode,open?"收起键盘":"展开键盘");
            if(open)keyboard.post(()->keyboard.requestRectangleOnScreen(
                    new Rect(0,0,keyboard.getWidth(),keyboard.getHeight()),false));
        });
        keyboard=stack(false);add(touch,keyboard,5);
        for(String s:new String[]{"1234567890","QWERTYUIOP","ASDFGHJKL","ZXCVBNM"})keys(keyboard,s);
        LinearLayout r=row(keyboard,6);
        shift=cell(r,"Shift",false,()->setShift(!shiftNext));
        cell(r,"退格",false,()->press(8));cell(r,"Tab",false,()->press(9));
        LinearLayout nav=row(keyboard,6);
        for(int j=0;j<4;j++){
            int vk=j+37;
            cell(nav,new String[]{"←","↑","→","↓"}[j],false,()->press(vk));
        }
        LinearLayout keys=row(keyboard,6);
        cell(keys,"空格",false,()->press(32));cell(keys,"回车",false,()->press(13));
        show(keyboard,false);
        LinearLayout typing=card(controls);
        heading(typing,"中文与长文本");
        line(typing,"双方先开启剪贴板共享。发送后等电脑收到，再按 Ctrl+V 粘贴。",5);
        text=field(typing,"输入要传给电脑的文字",true);
        LinearLayout words=row(typing,10);
        sendText=cell(words,"发送文字",true,()->submit(text.getText().toString()));
        cell(words,"Ctrl+V",false,()->ctrl('V'));
        LinearLayout host=card(p);
        heading(host,"从电脑查看这台手机");
        line(host,"在电脑端「远程桌面」发起请求。在手机上选择仅投屏，或授权电脑操作桌面和普通应用。每次都需本人确认系统投屏，通知须开启。",6);
        hostAccess=action(host,"远程触控设置",false,this::hostSettings);
    }
    private void hostSettings(){
        if(model.optJSONObject("sharing")!=null)return;
        new AlertDialog.Builder(this).setTitle("可选：远程触控")
                .setMessage("仅投屏不需要此权限。若希望电脑点按、滑动、返回和回到主页，请手动启用「连屿 · 远程触控」无障碍服务。\n\n仅在每次单独授权期间，服务根据前台窗口标识、活动与安全状态限制操作范围，不读取控件、文字或按键。可允许桌面和普通应用，也可自己勾选。\n\n对方可以看到共享画面。窗口过滤不能保证识别所有敏感页面，请先关闭私人通知，退出敏感应用。可从通知停止共享，或在系统设置中关闭服务。")
                .setNegativeButton("取消",null)
                .setPositiveButton("打开设置",(d,w)->PhoneHost.settings(this)).show();
    }
    private void lesson(LinearLayout p,int figure,String heading,String instructions){
        LinearLayout c=card(p),r=row(c,0);
        r.addView(title(heading,17,INK,true),new LinearLayout.LayoutParams(0,WRAP,1));
        r.addView(new IslandArt(this,figure,palette),lp(dp(88),dp(60)));
        TextView hint=line(c,instructions,5);hint.setLineSpacing(dp(5),1);
    }
    private void guidePage(LinearLayout p){
        lesson(p,IslandArt.PAIR,"01   配对电脑",
                "两端使用新版连屿，连接同一个可信 Wi-Fi。选择电脑名称，或手动输入电脑「设置」中的局域网 IPv4。核对两端三组验证码，完全一致才确认。\n找不到设备？检查专用网络防火墙是否允许 TCP / UDP 47830，访客网络可能隔离设备。");
        lesson(p,IslandArt.FILES,"02   文件与剪贴板",
                "在「互传」选择文件并发送，对方确认后开始。直连时须两端都选择相同的文件加密模式，明文文件仅建议在可信网络使用。\n文字共享要两端开启。电脑复制后，在手机点「复制电脑文字」；手机点「发送手机剪贴板文字」后，在电脑按 Ctrl+V。键鼠和剪贴板文字始终加密。");
        lesson(p,IslandArt.REMOTE,"03   手机遥控电脑",
                "「遥控 → 看画面」申请远程桌面，电脑允许后轻点画面、单指定位、长按拖动或双指滚动。点「放大画面」可横屏使用。选「仅键鼠」可节省流量，不传画面。发送中文后另按 Ctrl+V。离开遥控页或切后台即停止。");
        lesson(p,IslandArt.REMOTE,"04   电脑查看手机",
                "电脑在「远程桌面」发起请求。允许通知，核对来人并确认系统投屏。只看画面无需无障碍权限。\n如需操作，先在「遥控 → 远程触控设置」手动启用服务。收到请求后点「投屏并触控」，允许桌面与普通应用或自行勾选多项。投屏后，先在手机上回到桌面或打开已允许的应用。电脑随后可以点按、滑动、返回或回主页。\n设置、授权弹窗、连屿本身、屏幕边缘或无法识别的窗口可能暂停操作。即使无法操作，对方仍能看到共享画面。请避免分屏和敏感操作。退到后台不会停止，请点通知或红色按钮停止；锁屏、旋转或满 10 分钟会结束。");
        lesson(p,IslandArt.BRAND,"05   收起而不退出",
                "返回设备页，再按返回键即可收起。通过常驻通知或桌面小组件回来，传输仍由服务处理。若系统限制后台活动，连接可能中断。需要完全关闭时，在设备页点「退出连屿」。");
        lesson(p,IslandArt.PAIR,"06   跨网连接",
                "有虚拟网卡可先手填对方内网 IPv4。使用自建中继时，在「设备 → 手动连接 → 使用自建中继」填服务器地址与密钥。一端发出邀请，另一端填对方的 9 位 ID 和 8 位一次性密码，点「连接 ID」，再核对验证码。ID 只用于寻址，不是登录账号。也可用传统中继，一端等待、一端发起。");
        action(p,"添加桌面小组件",true,()->BridgeService.pin(this));
        line(p,"连屿 Linkloom  ·  0.6.2",14).setGravity(Gravity.CENTER);
    }
    private void refresh(){
        try{
            if(BridgeService.stopped()){
                closing=true;finishAndRemoveTask();return;
            }
            String data=BridgeService.snapshot();
            if(data==null||data.equals(lastSnapshot)&&!(awaitingRemote>0&&SystemClock.uptimeMillis()>=awaitingRemote))return;
            JSONObject next=new JSONObject(data);
            if(next.optJSONObject("link")==null)return;
            lastSnapshot=data;model=next;link=obj(model,"link");clip=obj(model,"clip");
            int sid=model.optInt("sid");
            if(seenSid!=sid){
                if(seenSid>=0)text.setText("");
                clearRemote();lastClipSerial=-1;
                seenSid=sid;
            }
            JSONArray note=arr(model,"note");
            if(note.length()>1 && note.optInt(0)!=lastNote){
                lastNote=note.optInt(0);
                if(lastNote>0)toast(note.optString(1));
            }
            render();checkPrompt();
        }catch(org.json.JSONException ignored){ /* service is still starting */ }
    }
    private void showProgress(String key,TextView v,ProgressBar bar,TextView end){
        JSONObject job=model.optJSONObject(key);
        boolean out="outgoing".equals(key);
        boolean active=job!=null&&"active".equals(job.optString("phase"));
        show(end,job!=null);show(bar,active);show(v,!out||job!=null);
        if(job==null){set(v,"没有正在接收的文件");return;}
        long total=job.optLong("total"),done=job.optLong("done");
        bar.setProgress((int)(1000.0*done/Math.max(1,total)));
        set(v,(active?(out?"正在发送":"正在接收"):(out?"等待对方接收":"请确认接收"))
                +"   "+bytes(done)+" / "+bytes(total)+"\n"+brief(arr(job,"items"),2));
    }
    private void render(){
        boolean idle=phase().isEmpty(), ready=ready();
        boolean udp=!model.isNull("udp_stun");
        set(udpStatus,udp?"本次运行已设置 STUN："+model.optString("udp_stun"):"默认关闭。双端配置 STUN 并确认中继配对后才尝试。");
        set(udpAction,udp?"修改 STUN":"配置 STUN");enable(udpAction,idle);
        show(udpOff,udp);enable(udpOff,idle);
        if(!idle&&accountDialog!=null)accountDialog.dismiss();
        JSONObject login=obj(model,"account");
        String user=login.optString("user");
        boolean accountBusy=login.optBoolean("busy"), signedIn=!user.isEmpty();
        String loginStatus=login.optString("status");
        set(accountStatus,(signedIn?user+" · "+login.optString("origin")+"\n":"")+
                (loginStatus.isEmpty()?"登录可选，不改变设备连接权限。":loginStatus));
        set(accountAction,signedIn?"退出账号":"登录账号");
        enable(accountAction,!accountBusy&&(signedIn||idle));
        show(accountCheck,signedIn);enable(accountCheck,!accountBusy);
        String peer=link.optString("peer");
        JSONObject cfg=obj(model,"config");
        set(local,cfg.optString("name","我的手机"));
        String own=model.optString("device_id");
        set(deviceId,own.isEmpty()?"":"ID  "+own);
        String secret=link.optString("invite");
        boolean waiting=foreground&&"dial".equals(phase())&&!secret.isEmpty();
        set(invitation,waiting?"本机 ID   "+link.optString("room")+"\n一次性密码   "+secret+
                "\n\n等候约 2 分钟 · 请仅私下告知受邀者。双方还须核对验证码。":"");
        show(invitation,waiting);
        enable(appearance,model.optJSONObject("sharing")==null);
        String state=ready?"已连接":idle?"未连接":"连接中";
        boolean changed=!TextUtils.equals(pill.getText(),state);
        set(pill,state);if(changed&&foreground)enter(pill,0,-4);
        set(heroTitle,ready?peer:idle?"寻找附近的电脑":"中继".equals(link.optString("route"))?"正在连接中继":"正在连接");
        set(heroNote,ready?(link.optString("route")+" · "+(link.optBoolean("encrypted")?"文件已加密":"文件明文")):
                idle?"同一 Wi-Fi 下打开两端连屿":link.optString("addr"));
        String err=idle?model.optString("last_error"):"";
        if(err.isEmpty())err=model.optString("listen_error");
        if(err.isEmpty())err=model.optString("discovery_error");
        set(warnings,err);show(warnings,!err.isEmpty());
        set(connectedActions,idle?"附近的设备":ready?"已配对":"配对中");
        show(deviceAction,!idle);set(deviceAction,ready?"断开连接":"取消连接");
        StringBuilder addresses=new StringBuilder();
        JSONArray nics=arr(model,"nics");
        for(int k=0;k<nics.length();k++){
            JSONObject n=nics.optJSONObject(k);if(n==null)continue;
            if(addresses.length()>0)addresses.append("  /  ");
            addresses.append(n.optString("ip"));
        }
        set(address,addresses.length()>0?"本机："+addresses:"输入电脑端「设置」里显示的地址");
        JSONArray peers=arr(model,"peers");
        String key=phase()+link.optString("addr")+peers;
        if(!nearbyKey.equals(key)){
            nearbyKey=key;nearby.removeAllViews();
            if(!idle){
                line(nearby,link.optString("addr"),5);
                if(ready){
                    LinearLayout links=row(nearby,10);
                    cell(links,"文件互传",true,()->select(1));cell(links,"远程控制",true,()->select(2));
                }
            }else if(peers.length()==0)line(nearby,"未发现设备，可用下方 IP 直连。",6);
            else for(int k=0;k<peers.length();k++){
                JSONObject pc=peers.optJSONObject(k);if(pc==null)continue;
                String dest=pc.optString("ip");LinearLayout r=row(nearby,10);
                TextView info=title(pc.optString("name")+"\n"+dest,14,INK,false);
                r.addView(info,new LinearLayout.LayoutParams(0,WRAP,1));
                r.addView(button("连接",false,()->dial(dest)),lp(dp(76),dp(46)));
            }
        }
        boolean encrypted=cfg.optBoolean("encrypted",false);
        if(!idle&&relayPanel.getVisibility()==View.VISIBLE){
            show(relayPanel,false);set(relayToggle,"使用自建中继");clearCredentials();
        }
        show(relayToggle,idle);
        set(encrypt,encrypted?"直连文件加密：开":"直连文件加密：关");
        enable(encrypt,idle);
        JSONArray files=arr(model,"queue");
        boolean busy=model.optJSONObject("outgoing")!=null || model.optBoolean("packing");
        set(queue,files.length()==0?"选择手机里的文件，接收方确认后传输。":brief(files,6));
        enable(pick,!busy);enable(send,!busy&&ready&&files.length()>0);
        set(send,ready?"发送"+(files.length()>0?" "+files.length()+" 项":""):"请先连接");
        show(clear,files.length()>0&&!busy);
        showProgress("outgoing",upload,upBar,endUpload);
        showProgress("incoming",download,downBar,endDownload);
        JSONArray records=arr(model,"history");StringBuilder log=new StringBuilder();
        for(int k=0;k<Math.min(records.length(),6);k++){
            JSONObject r=records.optJSONObject(k);if(r==null)continue;
            if(log.length()>0)log.append("\n\n");
            log.append(r.optBoolean("sent")?"发送":"接收").append(" · ").append(r.optString("result"))
                    .append("\n").append(brief(arr(r,"items"),1));
        }
        set(history,log.length()>0?log.toString():"本次运行还没有记录");
        refreshClipboard();
        int serial=clip.optInt("serial");
        if(serial!=lastClipSerial&&clip.optBoolean("enabled")&&!clip.optString("inbox").isEmpty())toast("电脑发来文字，前往「互传」复制");
        lastClipSerial=serial;
        renderRemote();
    }
    private void styleMode(TextView choice,boolean active,boolean unlocked){
        if(choice.isSelected()!=active||choice.getTag()==null){
            choice.setTag("mode");choice.setSelected(active);
            choice.setBackground(panel(active?SEA:MINT,12,0));choice.setTextColor(active?ON_SEA:SEA);
        }
        choice.setEnabled(unlocked);choice.setAlpha(unlocked||active?1f:.45f);
    }
    private void renderRemote(){
        boolean ready=ready();
        String peer=link.optString("peer");
        JSONObject share=model.optJSONObject("sharing");
        String side=share==null?"":share.optString("side");
        String phase=share==null?"":share.optString("phase");
        boolean host="phone".equals(side),receiving=host&&"receiving".equals(phase);
        show(hostStop,receiving);
        if(receiving)set(hostStop,(share.optBoolean("touch")?"投屏与触控中":"投屏中")+"  ·  立即停止");
        if(host&&requestSid>=0)clearRemote();
        if(share!=null||!ready||SystemClock.uptimeMillis()>=awaitingRemote)awaitingRemote=0;
        boolean local=requestSid>=0&&requestSid==seenSid&&ready&&foreground&&page==2;
        // After Activity recreation or late approval, never adopt an orphaned session.
        if(ready&&("view".equals(side)||"mobile".equals(side))&&!local)
            BridgeService.send("stop",share.optInt("id"),"",false);
        boolean asking=local&&(awaitingRemote>0||"asking".equals(phase));
        boolean allowed=local&&"sending".equals(phase)&&(showVideo?"view":"mobile").equals(side);
        int current=allowed?share.optInt("id"):0;
        if(current<=0&&controlId>0)clearRemote();
        if(share==null&&!asking)requestSid=-1;
        boolean live=current>0;
        if(live&&controlId!=current){
            pad.reset();setShift(false);controlId=current;
            if(showVideo)desktop.watch(seenSid,current);
            panes[2].post(()->panes[2].scrollTo(0,0));
        }
        boolean unlocked=share==null&&!asking;
        styleMode(viewMode,showVideo,unlocked);styleMode(padMode,!showVideo,unlocked);
        show(controls,live);show(hostAccess,unlocked);show(displaySlot,showVideo);
        show(pad,!showVideo);show(expandButton,showVideo);
        set(largeTitle,"正在控制 · "+peer);
        set(touchHint,showVideo?"轻点画面选择，滑动定位，长按拖动，两指上下滚动。放大后可横屏使用。":
                "单指滑动指针，两指上下滚动。电脑端按 Esc 可停止。");
        show(request,!host);
        enable(request,live||asking||unlocked&&!link.optBoolean("mobile"));
        set(request,live?"结束遥控":asking?"取消请求":!ready?"先连接电脑":showVideo?"请求远程桌面":"申请键鼠遥控");
        set(remoteHint,host?"手机正在处理投屏请求或共享画面。停止后才能遥控电脑。":
                live?"正在控制 "+peer+" · 离开本页即停止":asking?"请在电脑上同意本次控制":
                link.optBoolean("mobile")?"遥控需要连接 Windows 电脑。":
                showVideo?"电脑同意后，查看并操作其主屏。画面与键鼠始终加密。":"请看着电脑屏幕操作，不传输画面。");
    }
    private void askHost(long sid,long id){
        String key="host:"+sid+":"+id;
        if(key.equals(modalKey))return;
        dismissPrompt();
        if(PhoneHost.active(sid,id))return;
        modalKey=key;
        boolean control=PhoneHost.canControl(this);
        String who=link.optString("peer")+"  ·  "+link.optString("addr");
        AlertDialog.Builder dialog=new AlertDialog.Builder(this)
                .setTitle("允许电脑查看手机画面？")
                .setMessage(who+"\n\n仅限本次。对方可能看到你的屏幕、通知和输入内容。请先关闭敏感窗口。\n\n"
                        +(control?"「投屏并触控」还会允许对方点按、滑动、返回和回主页。下一步你可允许桌面和普通应用，或自行勾选。请勿进入支付、密码等敏感界面。":
                        "目前只支持观看。要允许操作，请先拒绝，在「遥控」里手动开启远程触控服务，再让电脑重新请求。")
                        +"\n\n下一步还需系统投屏授权和通知权限。切到后台会继续共享，点通知或顶部红色按钮即可停止。")
                .setCancelable(false)
                .setNegativeButton("拒绝",(d,b)->BridgeService.hostPermit(sid,id,false,false))
                .setPositiveButton("仅投屏",(d,b)->{
                    if(foreground&&key.equals(modalKey))PhoneHost.request(this,sid,id,false);
                });
        if(control)dialog.setNeutralButton("投屏并触控",(d,b)->{
            if(foreground&&key.equals(modalKey))PhoneHost.request(this,sid,id,true);
        });
        prompt=dialog.create();
        prompt.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        prompt.show();
        for(int i:new int[]{AlertDialog.BUTTON_POSITIVE,AlertDialog.BUTTON_NEUTRAL}){
            Button b=prompt.getButton(i);
            if(b!=null){
                b.setFilterTouchesWhenObscured(true);
                if(i==AlertDialog.BUTTON_NEUTRAL)b.setTextColor(palette.dark?0xffffaaa2:RED);
            }
        }
    }
    private void dismissPrompt(){
        if(prompt!=null){prompt.dismiss();prompt=null;}
        modalKey="";
    }
    private void checkPrompt(){
        JSONObject share=obj(model,"sharing");
        boolean host="phone".equals(share.optString("side"));
        if(ready()&&host&&"offer".equals(share.optString("phase"))){
            askHost(seenSid,share.optLong("id"));return;
        }
        JSONObject incoming=model.optJSONObject("incoming");
        boolean verify="verify".equals(phase())&&!link.optBoolean("confirmed");
        boolean offer=ready()&&incoming!=null&&"wait".equals(incoming.optString("phase"));
        int id=offer?incoming.optInt("id"):0;
        String key=!verify&&!offer?"":seenSid+":"+(verify?"pair":id)+(host?":projection":"");
        if(key.equals(modalKey))return;
        dismissPrompt();if(key.isEmpty())return;
        if(requestSid>=0)stopRemote();
        modalKey=key;
        String peer=link.optString("peer");
        String trust=link.optBoolean("encrypted")?"文件内容已加密。":"文件内容明文传输，仅在可信网络使用。";
        String content=verify?peer+"  ·  "+link.optString("addr")+"\n\n"+link.optString("code")
                +"\n\n请逐组核对两台设备上的验证码，不一致请断开。\n"+trust:
                peer+"  ·  "+bytes(incoming.optLong("total"))+"\n\n"+brief(arr(incoming,"items"),64)+"\n\n"+trust;
        AlertDialog.Builder dialog=new AlertDialog.Builder(this)
                .setTitle(verify?"核对验证码":"接收文件？")
                .setMessage(content).setCancelable(false)
                .setNegativeButton(verify?"断开":"拒绝",(d,b)->{
                    if(key.equals(modalKey))emit(verify?"quit":"reply",id,"",false);
                })
                .setPositiveButton(verify?"一致，确认连接":"接收",(d,b)->{
                    if(key.equals(modalKey))emit(verify?"confirm":"reply",id,"",true);
                });
        if(host)dialog.setNeutralButton("停止投屏",(d,b)->stopHost());
        prompt=dialog.show();
    }
}

