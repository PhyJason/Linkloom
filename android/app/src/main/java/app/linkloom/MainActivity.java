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
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.*;
import android.graphics.drawable.*;
import android.os.*;
import android.text.InputType;
import android.text.TextUtils;
import android.text.InputFilter;
import android.view.*;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;
import org.json.JSONArray;
import org.json.JSONObject;
import org.json.JSONException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;
import java.util.function.BooleanSupplier;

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
    private static final int PAD_HEIGHT=198;
    private static final String[] TABS={"设备","互传","遥控","教程"};
    private static final String[] QUALITIES={"saver","balanced","sharp"};
    private final Handler handler=new Handler(Looper.getMainLooper());
    private final ScrollView[] panes=new ScrollView[4];
    private final TextView[] tabs=new TextView[4];
    private final Runnable tick=new Runnable(){
        @Override public void run(){
            if(!foreground || closing) return;
            refresh();
            if(foreground&&!closing)handler.postDelayed(this,230);
        }
    };
    private LinearLayout root, nearby, controls, keyboard, clipCard, top, nav, theater, theaterScreen, displaySlot;
    private FrameLayout body;
    private AlertDialog accountDialog, bookDialog, optionsDialog, serviceDialog;
    private BooleanSupplier optionsValid;
    private LinearLayout chatCard, shelfCard, directCard;
    private EditText chatDraft, directText;
    private TextView chatPreview, chatToggle, chatLog, shelfHint, publish, browse;
    private boolean chatExpanded;
    private TextView bookStatus, bookOpen;
    private TextView accountStatus, accountAction, accountCheck, udpStatus, udpAction, udpOff;
    private TextView rtcStatus, rtcToggle;
    private TextView hostPasswordBtn;
    private LinearLayout nicList;
    private String nicKey="";
    private TextView pill, local, address, heroTitle, heroNote, warnings, connectedActions,
            deviceAction, queue, clear, pick, send, upload, download, history, endUpload, endDownload,
            clipLabel, clipAction, received, copyIn, fromPhone, sendText, remoteHint, request, mode, shift;
    private ProgressBar upBar, downBar;
    private EditText ip, dialPassword, text, relayServer, relaySecret, relayRoom, relayPin;
    private LinearLayout relayPanel;
    private TextView relayToggle, deviceId, invitation;
    private TextView viewMode, padMode, expandButton, hostStop, hostAccess, largeTitle,
            rateLabel, videoStats, touchModeButton, typeButton, padTitle;
    private LinearLayout padTools, padDock, padHome, padWorkspace, padLargeSlot;
    private DesktopSurface desktop;
    private boolean showVideo=true, expanded, padWide, videoStatsShown;
    private int padReturnOrientation;
    private Trackpad pad;
    private final TextView[] padButtons=new TextView[3];
    private JSONObject model=new JSONObject(), link=new JSONObject(), clip=new JSONObject();
    private int page, lastNote=-1, lastClipSerial=-1;
    private long controlId, requestSid=-1, seenSid=-1, switchingFrom;
    private boolean foreground, closing, shiftNext, bookPending;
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
        showOptions(new AlertDialog.Builder(this).setTitle("外观与动效").setView(sc)
                .setNegativeButton("取消",null).setPositiveButton("应用",(d,b)->{
                    if(!foreground||model.optJSONObject("sharing")!=null||!modalKey.isEmpty())return;
                    if(themeIndex==pending[0]&&calm==reduce.isChecked())return;
                    getPreferences(MODE_PRIVATE).edit().putInt("palette",pending[0])
                            .putBoolean("calm",reduce.isChecked()).apply();
                    recreate();
                }));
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
    private EditText sessionField(LinearLayout p,String hint){
        EditText field=field(p,hint,false);
        field.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE
                |android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        if(Build.VERSION.SDK_INT>=30)field.setImportantForContentCapture(View.IMPORTANT_FOR_CONTENT_CAPTURE_NO);
        return field;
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
    private JSONObject extra(){return obj(link,"extra");}
    private boolean supports(String feature){return ready()&&obj(extra(),"caps").optBoolean(feature);}
    private void emit(String op,long id,String value,boolean ok){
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
        loadStyle();
        super.onCreate(saved);
        if(Build.VERSION.SDK_INT>=30)getWindow().setDecorFitsSystemWindows(false);
        else getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                |View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN|View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                |(palette.dark?0:View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR|View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR));
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(SURFACE);
        root=stack(false);root.setBackgroundColor(BG);
        root.setOnApplyWindowInsetsListener((v,w)->{
            if(Build.VERSION.SDK_INT>=30){
                Insets i=w.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout()|WindowInsets.Type.ime());
                v.setPadding(i.left,i.top,i.right,i.bottom);
            }else v.setPadding(w.getSystemWindowInsetLeft(),w.getSystemWindowInsetTop(),
                    w.getSystemWindowInsetRight(),w.getSystemWindowInsetBottom());
            return w;
        });
        top=row(root,0);
        top.setPadding(dp(12),dp(11),dp(16),dp(8));
        top.addView(new IslandArt(this,IslandArt.BRAND,palette),lp(dp(47),dp(34)));
        TextView brand=title("连屿",18,INK,true);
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
        buildRemoteWorkspace();
        buildPadWorkspace();
        showVideo=saved==null||saved.getBoolean("video",true);
        setContentView(root);
        // PhoneWindow's insets controller depends on its installed DecorView.
        if(Build.VERSION.SDK_INT>=30){
            WindowInsetsController bars=getWindow().getInsetsController();
            int light=WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS|WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if(bars!=null)bars.setSystemBarsAppearance(palette.dark?0:light,light);
        }
        root.requestApplyInsets();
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

    private void buildRemoteWorkspace(){
        LinearLayout toolbar=row(theater,0);toolbar.setPadding(dp(8),dp(4),dp(8),dp(4));
        LinearLayout session=stack(false);
        largeTitle=title("",15,Color.WHITE,true);largeTitle.setSingleLine();largeTitle.setEllipsize(TextUtils.TruncateAt.END);
        session.addView(largeTitle,lp(FULL,WRAP));
        rateLabel=title("等待首帧",12,0xffb9d8df,false);
        rateLabel.setSingleLine();session.addView(rateLabel,lp(FULL,WRAP));
        toolbar.addView(session,new LinearLayout.LayoutParams(0,WRAP,1));
        toolbar.addView(button("还原",false,()->expand(false)),lp(dp(54),dp(44)));
        TextView leave=button("停止",true,this::stopRemote);leave.setBackground(panel(RED,12,0));
        leave.setTextColor(Color.WHITE);
        LinearLayout.LayoutParams end=lp(dp(54),dp(44));end.leftMargin=dp(7);toolbar.addView(leave,end);
        videoStats=title("",12,0xffb9d8df,false);
        videoStats.setPadding(dp(9),dp(2),dp(9),dp(5));
        videoStats.setSingleLine();videoStats.setEllipsize(TextUtils.TruncateAt.END);
        theater.addView(videoStats,lp(FULL,WRAP));show(videoStats,false);
        theaterScreen=stack(false);
        theater.addView(theaterScreen,new LinearLayout.LayoutParams(FULL,0,1));

        directCard=stack(false);
        directCard.setPadding(dp(8),0,dp(8),dp(5));
        theater.addView(directCard,lp(FULL,WRAP));
        LinearLayout input=row(directCard,2);
        directText=sessionField(input,"输入中文或单行文字");
        directText.setLayoutParams(new LinearLayout.LayoutParams(0,dp(44),1));
        directText.setFilters(new InputFilter[]{new InputFilter.LengthFilter(256)});
        directText.setOnEditorActionListener((v,action,event)->{
            if(action==android.view.inputmethod.EditorInfo.IME_ACTION_DONE
                    ||event!=null&&event.getKeyCode()==KeyEvent.KEYCODE_ENTER){
                if(event==null||event.getAction()==KeyEvent.ACTION_DOWN)sendDirectText();
                return true;
            }
            return false;
        });
        LinearLayout.LayoutParams send=lp(dp(58),dp(44));send.leftMargin=dp(6);
        input.addView(button("发送",true,this::sendDirectText),send);
        show(directCard,false);

        LinearLayout bottom=row(theater,0);
        bottom.setPadding(dp(8),dp(4),dp(8),dp(6));
        touchModeButton=cell(bottom,"触屏",true,this::toggleTouchMode);
        touchModeButton.setContentDescription("切换触屏或鼠标模式");
        typeButton=cell(bottom,"键盘",false,this::toggleRemoteKeyboard);
        cell(bottom,"右键",false,()->tapMouse("right"));
        cell(bottom,"更多",false,this::remoteTools);
    }

    private void buildPadWorkspace(){
        padWorkspace=stack(false);
        padWorkspace.setPadding(dp(10),dp(4),dp(10),dp(6));
        root.addView(padWorkspace,new LinearLayout.LayoutParams(FULL,0,1));
        LinearLayout toolbar=row(padWorkspace,0);
        padTitle=title("横屏触控板",16,INK,true);
        padTitle.setSingleLine();padTitle.setEllipsize(TextUtils.TruncateAt.END);
        toolbar.addView(padTitle,new LinearLayout.LayoutParams(0,WRAP,1));
        toolbar.addView(button("返回",false,()->widePad(false)),lp(dp(62),dp(46)));
        TextView stop=button("停止",true,this::stopRemote);
        stop.setBackground(panel(RED,12,0));stop.setTextColor(Color.WHITE);
        LinearLayout.LayoutParams end=lp(dp(62),dp(46));end.leftMargin=dp(7);
        toolbar.addView(stop,end);
        padLargeSlot=stack(false);
        LinearLayout.LayoutParams fill=new LinearLayout.LayoutParams(FULL,0,1);fill.topMargin=dp(6);
        padWorkspace.addView(padLargeSlot,fill);
        TextView hint=label(padWorkspace,"双击第二下拖动  ·  双指右键 / 滚动  ·  三指中键",12,SUB,5);
        hint.setSingleLine();hint.setEllipsize(TextUtils.TruncateAt.END);
        show(padWorkspace,false);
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
        if(padWide){widePad(false);return;}
        if(expanded){
            if(directCard.getVisibility()==View.VISIBLE)showRemoteKeyboard(false);
            else expand(false);
            return;
        }
        if(page!=0){select(0);return;}
        moveTaskToBack(true);
    }
    @Override public void onBackPressed(){back();}
    @Override protected void onSaveInstanceState(Bundle out){
        out.putInt("page",page);out.putBoolean("video",showVideo);super.onSaveInstanceState(out);
    }
    @Override protected void onNewIntent(Intent intent){
        super.onNewIntent(intent);
        // Relaunch from the launcher/widget after an explicit notification exit.
        if(!closing&&BridgeService.exited()){resetSession();BridgeService.launch(this);}
    }
    private AppUpdate appUpdate;

    @Override protected void onResume(){
        super.onResume();
        set(hostAccess,PhoneHost.canControl(this)?"远程触控服务：已开启":"远程触控设置");
        foreground=true;lastSnapshot="";handler.post(tick);
        if(appUpdate!=null)appUpdate.resume();
    }
    @Override protected void onPause(){
        stopRemote();foreground=false;handler.removeCallbacks(tick);
        clearCredentials();
        if(directText!=null)directText.getText().clear();
        // Re-read any still-valid invitation from the service on resume.
        lastSnapshot="";link.remove("invite");link.remove("extra");clearChat();
        set(invitation,"");show(invitation,false);
        dismissDialogs();
        super.onPause();
    }
    @Override protected void onActivityResult(int req,int result,Intent data){
        super.onActivityResult(req,result,data);
        if(!PhoneHost.onResult(this,req,result,data))BridgeService.result(this,req,result,data);
    }
    @Override protected void onDestroy(){
        dismissDialogs();
        if(desktop!=null)desktop.close();
        super.onDestroy();
    }
    private AlertDialog showOptions(AlertDialog.Builder builder){
        dismissOptions();
        AlertDialog dialog=builder.create();
        optionsDialog=dialog;
        dialog.setOnDismissListener(d->{if(optionsDialog==dialog){optionsDialog=null;optionsValid=null;}});
        dialog.show();
        return dialog;
    }
    private AlertDialog sessionOptions(AlertDialog.Builder builder,BooleanSupplier valid){
        dismissOptions();
        AlertDialog dialog=builder.create();
        optionsDialog=dialog;
        optionsValid=valid;
        dialog.setOnDismissListener(d->{if(optionsDialog==dialog){optionsDialog=null;optionsValid=null;}});
        Window w=dialog.getWindow();
        if(w!=null)w.addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.show();
        Button yes=dialog.getButton(AlertDialog.BUTTON_POSITIVE);
        if(yes!=null)yes.setFilterTouchesWhenObscured(true);
        return dialog;
    }
    private void dismissOptions(){
        optionsValid=null;
        if(optionsDialog!=null){optionsDialog.dismiss();optionsDialog=null;}
    }
    private void dismissDialogs(){
        PhoneHost.dismissPicker(this);
        dismissOptions();dismissBook();dismissPrompt();
        if(serviceDialog!=null){serviceDialog.dismiss();serviceDialog=null;}
        if(accountDialog!=null)accountDialog.dismiss();
    }
    private void resetSession(){
        dismissDialogs();clearRemote();clearCredentials();
        model=new JSONObject();link=new JSONObject();clip=new JSONObject();
        lastSnapshot="";seenSid=lastNote=lastClipSerial=-1;
        text.setText("");clearChat();render();
    }
    private void serviceFailed(String reason){
        if(serviceDialog!=null||isFinishing()||isDestroyed())return;
        resetSession();
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle("连接服务不可用")
                .setMessage(reason).setCancelable(false)
                .setPositiveButton("重试",(d,w)->{if(foreground&&!closing)BridgeService.launch(this);})
                .setNegativeButton("退出",(d,w)->exit()).create();
        serviceDialog=dialog;
        dialog.setOnDismissListener(d->{if(serviceDialog==dialog)serviceDialog=null;});
        dialog.show();
    }
    private void exit(){
        stopRemote();stopHost();closing=true;
        BridgeService.stop(this);finishAndRemoveTask();
    }
    @Override public void onWindowFocusChanged(boolean focus){
        super.onWindowFocusChanged(focus);
        if(!focus&&controlId>0){
            resetPad();desktop.resetTouch();setShift(false);
            BridgeService.send("event",controlId,"\"release\"",true);
        }
    }
    @Override public void onConfigurationChanged(Configuration updated){
        super.onConfigurationChanged(updated);
        if(pad!=null)resetPad();
        if(desktop!=null)desktop.resetTouch();
        if(root!=null)root.requestApplyInsets();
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
        heroTitle=label(hero,"连屿",20,INK,6);
        heroNote=line(hero,"",5);
        deviceId=label(hero,"",13,SEA,5);
        deviceId.setTypeface(Typeface.MONOSPACE,Typeface.BOLD);
        deviceId.setTextIsSelectable(true);
        warnings=label(p,"",13,palette.dark?0xffffaaa2:RED,10);

        LinearLayout manual=card(p);
        heading(manual,"连接设备");
        nicList=stack(false);add(hero,nicList,6);
        address=line(manual,"",4);address.setTextIsSelectable(true);show(address,false);
        android.content.SharedPreferences prefs=getSharedPreferences("profile",MODE_PRIVATE);
        ip=field(manual,"对方 IP",false);
        ip.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        ip.setText(prefs.getString("lastIp",""));
        dialPassword=field(manual,"连接密码（可选）",false);
        dialPassword.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
        String savedPassword=prefs.getString("dialPassword","");
        dialPassword.setText("admin".equalsIgnoreCase(savedPassword.trim())?"":savedPassword);
        dialPassword.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_GO);
        dialPassword.setOnEditorActionListener((v,action,event)->{dial(ip.getText().toString());return true;});
        action(manual,"连接",true,()->dial(ip.getText().toString()));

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

        LinearLayout opts=card(p);
        TextView updateButton=action(opts,"检查更新",false,()->{
            if(appUpdate!=null)appUpdate.click();
        });
        appUpdate=new AppUpdate(this,updateButton,()->phase().isEmpty()&&!model.optBoolean("packing"));
        heading(opts,"选项");
        hostPasswordBtn=action(opts,"本机连接密码",false,this::hostPasswordDialog);
        bookStatus=line(opts,"",6);
        bookOpen=action(opts,"本机设备簿",false,()->showBook(obj(model,"book")));
        rtcStatus=line(opts,"",4);show(rtcStatus,false);
        rtcToggle=action(opts,"WebRTC 直连",false,()->{
            if(!phase().isEmpty()||!model.has("rtc_enabled"))return;
            boolean current=model.optBoolean("rtc_enabled");
            emit("rtcToggle",0,"",!current);
        });
        relayToggle=action(opts,"使用自建中继",false,()->{
            boolean open=relayPanel.getVisibility()!=View.VISIBLE;
            show(relayPanel,open);
            set(relayToggle,open?"收起中继设置":"使用自建中继");
            if(!open)clearCredentials();
        });
        relayPanel=stack(false);add(opts,relayPanel,0);show(relayPanel,false);
        relayServer=field(relayPanel,"服务器地址，如 host:47831",false);
        relayServer.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        relaySecret=field(relayPanel,"32 位十六进制密钥",false);
        relaySecret.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
        relaySecret.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        label(relayPanel,"设备 ID 连接",15,INK,12);
        relayRoom=field(relayPanel,"对方 9 位设备 ID",false);
        relayRoom.setInputType(InputType.TYPE_CLASS_NUMBER);
        relayPin=field(relayPanel,"对方 8 位临时密码",false);
        relayPin.setInputType(InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        relayPin.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        LinearLayout invites=row(relayPanel,10);
        cell(invites,"发出邀请",false,()->relay(false,true));
        cell(invites,"连接 ID",true,()->relay(true,true));
        label(relayPanel,"兼容模式",14,INK,12);
        LinearLayout relayActions=row(relayPanel,8);
        cell(relayActions,"等待连接",false,()->relay(false,false));
        cell(relayActions,"发起连接",true,()->relay(true,false));
        udpStatus=line(relayPanel,"",6);
        udpAction=action(relayPanel,"配置 STUN",false,this::configureUdp);
        udpOff=action(relayPanel,"关闭 UDP 直连",false,()->emit("udpStun"));show(udpOff,false);
        accountStatus=line(opts,"",6);
        accountAction=action(opts,"登录自建账号",false,this::account);
        accountCheck=action(opts,"验证登录",false,()->emit("accountRefresh"));show(accountCheck,false);
        LinearLayout foot=row(p,12);
        cell(foot,"桌面小组件",false,()->BridgeService.pin(this));
        cell(foot,"教程",false,()->select(3));
        TextView exit=action(p,"退出连屿",false,()->showOptions(new AlertDialog.Builder(this)
                .setTitle("退出连屿？")
                .setNegativeButton("取消",null).setPositiveButton("退出",(d,w)->exit())));
        exit.setTextColor(SUB);exit.setBackgroundColor(BG);
    }
    private void hostPasswordDialog(){
        if(!foreground||closing||!phase().isEmpty())return;
        LinearLayout form=stack(false);form.setPadding(dp(22),dp(6),dp(22),dp(10));
        EditText pw=field(form,"留空使用手动授权",false);
        pw.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD);
        pw.setFilters(new InputFilter[]{new InputFilter.LengthFilter(64)});
        pw.setText(obj(model,"config").optString("password",""));
        line(form,"密码通过后自动拥有远控、文件与剪贴板权限。",6);
        showOptions(new AlertDialog.Builder(this).setTitle("本机连接密码").setView(form)
                .setNegativeButton("取消",null)
                .setPositiveButton("保存",(d,w)->emit("setPassword",0,pw.getText().toString().trim(),false)));
    }
    private void dismissBook(){
        if(bookDialog!=null){AlertDialog old=bookDialog;bookDialog=null;old.dismiss();}
    }
    private void presentBook(AlertDialog dialog){
        dismissBook();
        bookDialog=dialog;
        dialog.setOnDismissListener(d->{if(bookDialog==dialog)bookDialog=null;});
        dialog.show();
    }
    private boolean canOpenBook(){
        return foreground&&!closing&&prompt==null&&model.has("book");
    }
    private String bookAddress(JSONObject entry){
        JSONObject target=obj(entry,"target");
        return "relay".equals(target.optString("kind"))
                ?target.optString("device_id")+" · "+target.optString("server")
                :target.optString("ip");
    }
    private void showBook(JSONObject book){
        showBook(book,null);
    }
    private void showBook(JSONObject book,String group){
        if(!canOpenBook()||bookPending)return;
        String fault=book.optString("error");
        JSONArray entries=arr(book,"entries");
        String title=group==null?"本机设备簿":group.isEmpty()?"未分组":group;
        AlertDialog.Builder b=new AlertDialog.Builder(this).setTitle(title)
                .setNegativeButton("关闭",null);
        if(!fault.isEmpty()){
            b.setMessage(fault+"\n\n无法载入时不会覆盖原数据。")
                    .setNeutralButton("重新读取",(d,w)->mutateBook("reload",0,null,()->{}));
        }else if(entries.length()==0){
            b.setMessage("还没有收藏。收藏只保存名称和连接地址；接收方仍需授权连接。");
        }else{
            ArrayList<JSONObject> visible=new ArrayList<>();
            ArrayList<CharSequence> labels=new ArrayList<>();
            boolean tagged=false;
            for(int i=0;i<entries.length();i++){
                JSONObject entry=entries.optJSONObject(i);
                if(entry==null)continue;
                String tag=entry.optString("tag");
                tagged|=!tag.isEmpty();
                if(group!=null&&!group.equals(tag))continue;
                visible.add(entry);
                labels.add(entry.optString("alias")+
                        (group==null&&!tag.isEmpty()?"  ·  "+tag:"")+"\n"+bookAddress(entry));
            }
            if(labels.isEmpty())b.setMessage("这一组暂时没有设备。");
            else b.setItems(labels.toArray(new CharSequence[0]),(d,i)->showBookEntry(visible.get(i)));
            if(group!=null)b.setNeutralButton("全部设备",(d,w)->showBook(obj(model,"book")));
            else if(tagged)b.setNeutralButton("按标签分组",(d,w)->chooseBookGroup(obj(model,"book")));
        }
        if(fault.isEmpty())b.setPositiveButton("添加设备",(d,i)->editBook(0,"","","","",""));
        presentBook(b.create());
    }
    private void chooseBookGroup(JSONObject book){
        if(!canOpenBook()||bookPending)return;
        if(!book.optString("error").isEmpty()){showBook(book);return;}
        TreeMap<String,Integer> groups=new TreeMap<>();
        JSONArray entries=arr(book,"entries");
        for(int i=0;i<entries.length();i++){
            JSONObject entry=entries.optJSONObject(i);
            if(entry!=null)groups.merge(entry.optString("tag"),1,Integer::sum);
        }
        if(groups.isEmpty()){showBook(book);return;}
        ArrayList<String> tags=new ArrayList<>();
        ArrayList<CharSequence> labels=new ArrayList<>();
        for(Map.Entry<String,Integer> group:groups.entrySet()){
            String tag=group.getKey();
            tags.add(tag);
            labels.add((tag.isEmpty()?"未分组":tag)+" · "+group.getValue()+" 台");
        }
        presentBook(new AlertDialog.Builder(this).setTitle("设备分组")
                .setItems(labels.toArray(new CharSequence[0]),(d,i)->showBook(obj(model,"book"),tags.get(i)))
                .setNegativeButton("返回",(d,w)->showBook(obj(model,"book"))).create());
    }
    private void showBookEntry(JSONObject entry){
        if(!canOpenBook()||bookPending)return;
        JSONObject target=obj(entry,"target");
        boolean relay="relay".equals(target.optString("kind"));
        int id=entry.optInt("id");
        if(id<=0)return;
        AlertDialog.Builder b=new AlertDialog.Builder(this).setTitle(entry.optString("alias"))
                .setMessage(bookAddress(entry)+"\n\n仅预填地址，不会自动连接。")
                .setNegativeButton("返回",(d,w)->showBook(obj(model,"book")))
                .setNeutralButton("删除",(d,w)->presentBook(new AlertDialog.Builder(this)
                        .setTitle("删除此收藏？")
                        .setMessage("仅从本机设备簿移除，不会更改远端设备。")
                        .setNegativeButton("取消",(c,k)->showBookEntry(entry))
                        .setPositiveButton("删除",(c,k)->mutateBook("remove",id,null,()->{})).create()));
        if(phase().isEmpty())b.setPositiveButton("预填连接",(d,w)->prefillBook(entry));
        AlertDialog detail=b.create();
        LinearLayout content=stack(false);content.setPadding(dp(22),0,dp(22),dp(10));
        action(content,"编辑收藏",false,()->editBook(id,entry.optString("alias"),entry.optString("tag"),
                target.optString("ip"),relay?target.optString("device_id"):"",target.optString("server")));
        detail.setView(content);
        presentBook(detail);
    }
    private void prefillBook(JSONObject entry){
        if(!canOpenBook()||!phase().isEmpty()){toast("请先断开当前连接");return;}
        JSONObject target=obj(entry,"target");
        clearCredentials();
        boolean useRelay="relay".equals(target.optString("kind"));
        if(useRelay){
            ip.setText("");relayServer.setText(target.optString("server"));relayRoom.setText(target.optString("device_id"));
        }else{
            ip.setText(target.optString("ip"));relayServer.setText("");relayRoom.setText("");
        }
        show(relayPanel,useRelay);set(relayToggle,useRelay?"收起中继设置":"使用自建中继");
        toast(useRelay?"已预填设备 ID，请输入本次密码和实例密钥":"已预填地址，点「连接电脑」发起连接");
        View field=useRelay?relayServer:ip;
        field.post(()->field.requestRectangleOnScreen(new Rect(0,0,field.getWidth(),field.getHeight()+dp(64)),false));
    }
    private void editBook(int id,String alias,String tag,String address,String room,String server){
        if(!canOpenBook()||bookPending)return;
        if(!obj(model,"book").optString("error").isEmpty()){showBook(obj(model,"book"));return;}
        LinearLayout form=stack(false);form.setPadding(dp(22),dp(4),dp(22),dp(16));
        line(form,"只保存标签和连接地址。不会保存中继密钥、密码或授权。",5);
        EditText name=field(form,"设备别名",false), label=field(form,"标签（可选）",false);
        name.setFilters(new InputFilter[]{new InputFilter.LengthFilter(64)});
        label.setFilters(new InputFilter[]{new InputFilter.LengthFilter(48)});
        name.setText(alias);label.setText(tag);
        Spinner kind=new Spinner(this);
        ArrayAdapter<String> types=new ArrayAdapter<>(this,android.R.layout.simple_spinner_item,new String[]{"IPv4 直连","设备 ID / 自建中继"});
        types.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        kind.setAdapter(types);kind.setContentDescription("设备连接方式");add(form,kind,10);
        EditText lan=field(form,"内网 / 虚拟网 IPv4 地址",false), device=field(form,"对方 9 位设备 ID",false),
                rendezvous=field(form,"中继 IPv4 或域名:端口",false);
        lan.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        device.setInputType(InputType.TYPE_CLASS_NUMBER);device.setFilters(new InputFilter[]{new InputFilter.LengthFilter(9)});
        rendezvous.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        rendezvous.setFilters(new InputFilter[]{new InputFilter.LengthFilter(255)});
        lan.setText(address);device.setText(room);rendezvous.setText(server);
        kind.setSelection(room.isEmpty()?0:1);
        Runnable update=()->{boolean relay=kind.getSelectedItemPosition()==1;show(lan,!relay);show(device,relay);show(rendezvous,relay);};
        kind.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
            @Override public void onItemSelected(AdapterView<?> p,View v,int n,long k){update.run();}
            @Override public void onNothingSelected(AdapterView<?> p){update.run();}
        });
        update.run();
        ScrollView sc=new ScrollView(this);sc.addView(form);
        AlertDialog edit=new AlertDialog.Builder(this).setTitle(id==0?"添加收藏":"编辑收藏").setView(sc)
                .setNegativeButton("取消",null).setPositiveButton("保存",null).create();
        presentBook(edit);
        Button save=edit.getButton(AlertDialog.BUTTON_POSITIVE);
        save.setOnClickListener(v->{
            if(!canOpenBook()||bookPending)return;
            String n=name.getText().toString().trim();
            if(n.isEmpty()){name.setError("请填写设备别名");return;}
            boolean relay=kind.getSelectedItemPosition()==1;
            try{
                JSONObject target=new JSONObject().put("kind",relay?"relay":"lan");
                if(relay){
                    String to=device.getText().toString().trim(), host=rendezvous.getText().toString().trim();
                    if(!to.matches("[1-9][0-9]{8}")){device.setError("请填写对方 9 位 ID");return;}
                    if(to.equals(model.optString("device_id"))){device.setError("请填写另一台设备的 ID");return;}
                    if(host.isEmpty()){rendezvous.setError("请填写中继地址和端口");return;}
                    target.put("device_id",to).put("server",host);
                }else{
                    String host=lan.getText().toString().trim();
                    if(!host.matches("(0|[1-9][0-9]{0,2})(\\.(0|[1-9][0-9]{0,2})){3}")){
                        lan.setError("请填写内网 IPv4 地址");return;
                    }
                    for(String digit:host.split("\\."))if(Integer.parseInt(digit)>255){
                        lan.setError("IPv4 地址每段须为 0–255");return;
                    }
                    target.put("ip",host);
                }
                JSONObject draft=new JSONObject().put("alias",n).put("tag",label.getText().toString().trim()).put("target",target);
                save.setEnabled(false);
                mutateBook("save",id,draft,()->save.setEnabled(true));
            }catch(JSONException e){toast("设备簿表单不可用");}
        });
    }
    private void mutateBook(String op,int id,JSONObject draft,Runnable onFinish){
        if(!canOpenBook()||bookPending){onFinish.run();return;}
        try{
            JSONObject request=new JSONObject().put("op",op);
            if(!"reload".equals(op))request.put("id",id);
            if(draft!=null)request.put("draft",draft);
            bookPending=true;
            BridgeService.editBook(request,response->{
                bookPending=false;onFinish.run();
                if(!canOpenBook())return;
                JSONObject book=response.optJSONObject("book");
                if(book!=null){try{model.put("book",book);}catch(JSONException ignored){}}
                if(response.optBoolean("ok")){
                    if(!"reload".equals(op))toast("设备簿已更新");
                    showBook(obj(model,"book"));
                }else toast(response.optString("message","设备簿操作失败"));
            });
        }catch(JSONException e){bookPending=false;onFinish.run();toast("设备簿请求不可用");}
    }
    private void configureUdp(){
        if(!foreground||closing||!phase().isEmpty())return;
        LinearLayout form=stack(false);form.setPadding(dp(22),dp(5),dp(22),dp(10));
        line(form,"请只用获准使用的 STUN 服务。它会看到公网地址。连接授权后才尝试直连，失败时保留中继。仅本次运行有效。",6);
        EditText endpoint=field(form,"STUN 公网 IPv4:端口",false);
        endpoint.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);
        if(!model.isNull("udp_stun"))endpoint.setText(model.optString("udp_stun"));
        AlertDialog d=showOptions(new AlertDialog.Builder(this).setTitle("配置 UDP 直连尝试").setView(form)
                .setNegativeButton("取消",null).setPositiveButton("启用",null));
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
        username.setText("admin");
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
        String ipText=addr.trim();
        if(!ipText.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}(:47830)?")){toast("请输入有效的 IPv4 地址");return;}
        String pw=dialPassword==null?"":dialPassword.getText().toString();
        getSharedPreferences("profile",MODE_PRIVATE).edit()
                .putString("lastIp",ipText).putString("dialPassword",pw).apply();
        BridgeService.dial(ipText,pw);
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
        JSONObject j=model.optJSONObject(job);if(j!=null)emit("cancel",j.optLong("id"),"",false);
    }
    private void filesPage(LinearLayout p){
        LinearLayout sendCard=card(p);
        heading(sendCard,"发送文件");
        queue=line(sendCard,"",8);
        LinearLayout row=row(sendCard,10);
        pick=cell(row,"选择文件",false,()->BridgeService.pick(this));
        send=cell(row,"发送",true,()->emit("send"));
        clear=action(sendCard,"清空待发文件",false,()->emit("clear"));
        upload=line(sendCard,"",8);upBar=bar(sendCard);
        endUpload=action(sendCard,"取消发送",false,()->cancel("outgoing"));
        LinearLayout target=card(p);
        heading(target,"接收文件");
        download=line(target,"",8);downBar=bar(target);
        endDownload=action(target,"取消接收",false,()->cancel("incoming"));
        line(target,Build.VERSION.SDK_INT>=29?"保存：下载 / Linkloom":"保存：应用下载目录",8);
        shelfCard=card(p);heading(shelfCard,"共享文件");
        shelfHint=line(shelfCard,"",6);
        publish=action(shelfCard,"共享待发清单",false,this::togglePublish);
        browse=action(shelfCard,"浏览对方共享",true,this::browseFiles);
        chatCard=card(p);heading(chatCard,"会话聊天");
        if(Build.VERSION.SDK_INT>=30)chatCard.setImportantForContentCapture(View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS);
        chatPreview=label(chatCard,"",15,INK,8);
        chatPreview.setBackground(panel(MINT,12,0));chatPreview.setPadding(dp(12),dp(10),dp(12),dp(10));
        chatPreview.setMaxLines(2);chatPreview.setEllipsize(TextUtils.TruncateAt.END);
        chatDraft=sessionField(chatCard,"单行消息，最多 1024 字节");
        chatDraft.setFilters(new InputFilter[]{new InputFilter.LengthFilter(1024)});
        chatDraft.setOnEditorActionListener((v,action,event)->{
            if(action==android.view.inputmethod.EditorInfo.IME_ACTION_DONE
                    ||(event!=null&&event.getKeyCode()==KeyEvent.KEYCODE_ENTER)){
                if(event==null||event.getAction()==KeyEvent.ACTION_DOWN)sendChat();
                return true;
            }
            return false;
        });
        LinearLayout chatActions=row(chatCard,10);
        chatToggle=cell(chatActions,"展开记录",false,()->{chatExpanded=!chatExpanded;renderChat();});
        cell(chatActions,"发送消息",true,this::sendChat);
        chatLog=label(chatCard,"",14,INK,12);show(chatLog,false);
        clipCard=card(p);heading(clipCard,"共享剪贴板");
        clipLabel=line(clipCard,"",6);
        clipAction=action(clipCard,"开启本次共享",false,()->emit("clip",0,"",!clip.optBoolean("local")));
        fromPhone=action(clipCard,"发送手机剪贴板文字",true,this::sendClipboard);
        received=line(clipCard,"",8);received.setMaxLines(4);received.setEllipsize(TextUtils.TruncateAt.END);
        copyIn=action(clipCard,"复制电脑文字",false,this::copyInbox);
        LinearLayout records=card(p);heading(records,"最近传输");
        history=line(records,"",8);
    }

    private static boolean validChat(String text){
        if(text.trim().isEmpty()||text.getBytes(StandardCharsets.UTF_8).length>1024)return false;
        boolean content=false;
        for(int i=0;i<text.length();i++){
            char c=text.charAt(i);
            if(Character.isISOControl(c)||c>='\u2028'&&c<='\u202e'||c>='\u2066'&&c<='\u2069')return false;
            if(!Character.isWhitespace(c)&&!Character.isSpaceChar(c))content=true;
        }
        return content;
    }
    private static String chatLine(JSONObject line){
        if(line==null)return "";
        return (line.optBoolean("mine")?"我：":"对方：")+line.optString("text");
    }
    private void clearChat(){
        chatExpanded=false;
        if(chatDraft!=null)chatDraft.getText().clear();
        if(chatPreview!=null)set(chatPreview,"");
        if(chatLog!=null){set(chatLog,"");show(chatLog,false);}
    }
    private void sendChat(){
        if(!foreground||closing||!supports("chat"))return;
        String text=chatDraft.getText().toString();
        if(!validChat(text)){
            toast("仅支持 1–1024 字节的单行消息");return;
        }
        emit("chat",0,text,false);
        chatDraft.getText().clear();
    }
    private void renderChat(){
        boolean on=supports("chat");
        show(chatCard,false);
        if(!on){clearChat();return;}
        JSONArray messages=arr(extra(),"messages");
        int count=messages.length();
        if(count==0){
            chatExpanded=false;
            set(chatPreview,"本次会话还没有消息");
            set(chatToggle,"展开记录 (0)");enable(chatToggle,false);
            set(chatLog,"");show(chatLog,false);
            return;
        }
        set(chatPreview,chatLine(messages.optJSONObject(count-1)));
        enable(chatToggle,true);
        set(chatToggle,chatExpanded?"收起记录":"展开记录 ("+count+")");
        show(chatLog,chatExpanded);
        if(chatExpanded){
            StringBuilder log=new StringBuilder();
            int start=Math.max(0,count-32);
            for(int k=start;k<count;k++){
                String line=chatLine(messages.optJSONObject(k));
                if(line.isEmpty())continue;
                if(log.length()>0)log.append('\n');
                log.append(line);
            }
            set(chatLog,log.toString());
        }else set(chatLog,"");
    }
    private void togglePublish(){
        if(!foreground||closing||!supports("shelf"))return;
        if(extra().optLong("published")!=0){
            emit("publish",0,"",false);return;
        }
        JSONArray files=arr(model,"queue");
        boolean busy=model.optJSONObject("outgoing")!=null||model.optBoolean("packing");
        if(busy||model.optJSONObject("sharing")!=null||files.length()==0){
            toast(files.length()==0?"请先选择待发文件":"当前有传输或远控任务，暂不能共享清单");return;
        }
        emit("publish",0,"",true);
    }
    private void browseFiles(){
        if(!foreground||closing||!supports("shelf"))return;
        long remoteId=extra().optLong("remote_id");
        JSONArray remote=arr(extra(),"remote");
        if(remoteId<=0||remote.length()==0)return;
        if(model.optJSONObject("incoming")!=null||extra().optLong("waiting")!=0){
            toast("请等待当前接收或取件请求完成");return;
        }
        CharSequence[] labels=new CharSequence[remote.length()];
        for(int i=0;i<remote.length();i++){
            JSONObject item=remote.optJSONObject(i);
            labels[i]=item==null?"不可用的文件":item.optString("name")+"\n"+bytes(item.optLong("size"));
        }
        AlertDialog.Builder b=new AlertDialog.Builder(this)
                .setTitle(link.optString("peer")+" 的共享文件")
                .setItems(labels,(d,slot)->{
                    if(foreground&&!closing&&supports("shelf")
                            &&extra().optLong("remote_id")==remoteId
                            &&extra().optLong("waiting")==0
                            &&model.optJSONObject("incoming")==null)
                        emit("fetch",remoteId,String.valueOf(slot),false);
                })
                .setNegativeButton("关闭",null);
        AlertDialog dialog=sessionOptions(b,()->supports("shelf")
                &&extra().optLong("remote_id")==remoteId
                &&extra().optLong("waiting")==0
                &&model.optJSONObject("incoming")==null);
        ListView list=dialog.getListView();
        if(list!=null)list.setFilterTouchesWhenObscured(true);
    }
    private void renderShelf(){
        boolean on=supports("shelf");
        show(shelfCard,false);
        if(!on)return;
        long published=extra().optLong("published");
        long remoteId=extra().optLong("remote_id");
        JSONArray remote=arr(extra(),"remote");
        long waiting=extra().optLong("waiting");
        JSONArray files=arr(model,"queue");
        boolean busy=model.optJSONObject("outgoing")!=null||model.optBoolean("packing");
        JSONObject share=model.optJSONObject("sharing");
        boolean canPublish=published!=0||(!busy&&share==null&&files.length()>0);
        boolean hasRemote=remoteId>0&&remote.length()>0;
        boolean incomingBusy=model.optJSONObject("incoming")!=null||waiting!=0;
        StringBuilder hint=new StringBuilder();
        if(published!=0)hint.append("已共享 ").append(files.length()).append(" 项");
        else if(hasRemote)hint.append("对方已共享 ").append(remote.length()).append(" 项");
        if(waiting!=0)hint.append(hint.length()>0?" · ":"").append("取件中…");
        set(shelfHint,hint.toString());
        show(shelfHint,hint.length()>0);
        set(publish,published!=0?"撤回共享清单":"共享待发清单");
        enable(publish,canPublish);
        set(browse,waiting!=0?"等待对方同意取件…":hasRemote?"浏览对方共享 ("+remote.length()+")":"对方暂未共享清单");
        enable(browse,hasRemote&&!incomingBusy);
    }

    private void refreshClipboard(){
        boolean enabled=ready()&&clip.optBoolean("enabled"), mine=clip.optBoolean("local");
        set(clipLabel,!ready()?"连接后开启":enabled?"同步中":mine?"等待对方":clip.optBoolean("remote")?"对方已开启":"未开启");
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
    private void updateWorkspaceVisibility(){
        boolean inline=!expanded&&!padWide;
        show(top,inline);show(body,inline);show(nav,inline);
        show(theater,expanded);show(padWorkspace,padWide);
    }
    private void widePad(boolean full){
        if(padWide==full||full&&(showVideo||expanded||!controlling()))return;
        resetPad();
        if(root.getWindowToken()!=null)
            getSystemService(InputMethodManager.class).hideSoftInputFromWindow(root.getWindowToken(),0);
        padWide=full;
        ((ViewGroup)padDock.getParent()).removeView(padDock);
        if(full){
            padReturnOrientation=getRequestedOrientation();
            pad.setLayoutParams(new LinearLayout.LayoutParams(FULL,0,1));
            padLargeSlot.addView(padDock,lp(FULL,FULL));
        }else{
            pad.setLayoutParams(lp(FULL,dp(PAD_HEIGHT)));
            padHome.addView(padDock,lp(FULL,WRAP));
        }
        updateWorkspaceVisibility();
        setRequestedOrientation(full?ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE:padReturnOrientation);
    }
    private void resetPad(){
        if(pad!=null)pad.reset();
        for(TextView button:padButtons)if(button!=null)button.setPressed(false);
    }
    private void expand(boolean full){
        if(expanded==full||full&&(!showVideo||padWide||controlId==0))return;
        desktop.resetTouch();
        if(!full)showRemoteKeyboard(false);
        if(root.getWindowToken()!=null)
            getSystemService(InputMethodManager.class).hideSoftInputFromWindow(root.getWindowToken(),0);
        expanded=full;
        ((ViewGroup)desktop.getParent()).removeView(desktop);
        if(full)theaterScreen.addView(desktop,lp(FULL,FULL));
        else displaySlot.addView(desktop,lp(FULL,WRAP));
        updateWorkspaceVisibility();
    }
    private void resetRemoteViews(){
        if(padWide)widePad(false);else resetPad();
        controlId=0;
        expand(false);
        if(desktop!=null)desktop.stop();
        setShift(false);
        if(directText!=null)directText.getText().clear();
        if(rateLabel!=null)set(rateLabel,"等待首帧");
        videoStatsShown=false;
        if(videoStats!=null){show(videoStats,false);set(videoStats,"");}
        if(keyboard!=null)show(keyboard,false);
        if(mode!=null)set(mode,"展开键盘");
        if(controls!=null)show(controls,false);
    }
    private void clearRemote(){
        resetRemoteViews();
        requestSid=-1;awaitingRemote=0;switchingFrom=0;
    }
    private void beginSwitch(long oldId){
        switchingFrom=oldId;
        resetRemoteViews();
        requestSid=seenSid;
        awaitingRemote=SystemClock.uptimeMillis()+2500;
        lastSnapshot="";
        renderRemote();
    }
    private void stopRemote(){
        // Pausing to answer Android's projection consent must NOT cancel a phone host offer.
        if(requestSid<0&&controlId==0)return;
        JSONObject share=obj(model,"sharing");
        if(requestSid==seenSid&&!"phone".equals(share.optString("side")))
            BridgeService.send("stop",switchingFrom>0?0:share.optLong("id",controlId),"",false);
        clearRemote();lastSnapshot="";
        set(request,"正在结束…");enable(request,false);
    }
    private void setQuality(int idx){
        if(!foreground||closing||!showVideo||controlId<=0||requestSid!=seenSid||!supports("desktop"))return;
        if(idx<0||idx>=QUALITIES.length)return;
        emit("quality",controlId,QUALITIES[idx],false);
    }
    private boolean videoSession(long session){
        return foreground&&!closing&&page==2&&showVideo&&session>0&&controlId==session
                &&requestSid==seenSid&&ready();
    }
    private boolean snapshotMode(){
        return supports("picture_mode")&&!"stream".equals(obj(extra(),"view").optString("picture_mode"));
    }
    private void toggleTouchMode(){
        if(!videoSession(controlId)||snapshotMode())return;
        boolean mouse=!desktop.mouseMode();
        desktop.setMouseMode(mouse);
        set(touchModeButton,mouse?"鼠标":"触屏");
        toast(mouse?"滑动移动指针，双指轻点右键 · 双指捏合缩放":
                "点哪里就点电脑哪里 · 长按拖动，双指捏合缩放");
    }
    private void toggleRemoteKeyboard(){
        if(!videoSession(controlId))return;
        if(!supports("desktop")){toast("请先更新电脑端以使用手机键盘");return;}
        showRemoteKeyboard(directCard.getVisibility()!=View.VISIBLE);
    }
    private void showRemoteKeyboard(boolean open){
        if(directCard==null)return;
        if(!open){
            if(directText.getWindowToken()!=null)
                getSystemService(InputMethodManager.class).hideSoftInputFromWindow(directText.getWindowToken(),0);
            directText.clearFocus();
        }
        show(directCard,open);
        if(open){
            final long session=controlId;
            directText.requestFocus();
            directText.post(()->{
                if(expanded&&videoSession(session)&&directCard.getVisibility()==View.VISIBLE)
                    getSystemService(InputMethodManager.class).showSoftInput(directText,InputMethodManager.SHOW_IMPLICIT);
            });
        }
    }
    private void chooseQuality(){
        final long session=controlId;
        if(!videoSession(session)||!supports("desktop"))return;
        JSONObject view=obj(extra(),"view");
        int current="saver".equals(view.optString("quality"))?0:"sharp".equals(view.optString("quality"))?2:1;
        AlertDialog dialog=sessionOptions(new AlertDialog.Builder(this).setTitle("远程画质")
                        .setSingleChoiceItems(new CharSequence[]{"省流","均衡","清晰"},current,(d,idx)->{
                            d.dismiss();
                            if(videoSession(session))setQuality(idx);
                        }).setNegativeButton("关闭",null),
                ()->videoSession(session)&&supports("desktop"));
        if(dialog.getListView()!=null)dialog.getListView().setFilterTouchesWhenObscured(true);
    }
    private void shortcuts(){
        final long session=controlId;
        final long connection=seenSid;
        if(!videoSession(session))return;
        CharSequence[] labels={"回车","退格","Tab","↑","↓","←","→","Ctrl+A","Ctrl+C","Ctrl+V","Ctrl+Z","Alt+Tab","F5"};
        int[] keys={13,8,9,38,40,37,39,65,67,86,90,9,116};
        AlertDialog dialog=sessionOptions(new AlertDialog.Builder(this).setTitle("发送快捷键")
                        .setItems(labels,(d,idx)->{
                            // Wait for the dialog to return focus; reject stale
                            // selections on a changed connection or request.
                            handler.postDelayed(()->{
                                if(connection!=seenSid||!videoSession(session)||!controlling())return;
                                if(idx>=7&&idx<=10)ctrl(keys[idx]);
                                else if(idx==11){key(164,true);press(9);key(164,false);}
                                else press(keys[idx]);
                            },100);
                        }).setNegativeButton("关闭",null),()->videoSession(session)&&seenSid==connection);
        if(dialog.getListView()!=null)dialog.getListView().setFilterTouchesWhenObscured(true);
    }
    private String currentFrameRate(){
        return obj(extra(),"view").optString("frame_rate","auto");
    }
    private void chooseFrameRate(){
        final long session=controlId,connection=seenSid;
        BooleanSupplier same=()->seenSid==connection&&videoSession(session)&&supports("frame_rate");
        if(!same.getAsBoolean())return;
        LinearLayout content=stack(false);content.setPadding(dp(24),0,dp(24),0);
        EditText fps=field(content,"1–120 fps（留空为自动）",false);
        fps.setInputType(InputType.TYPE_CLASS_NUMBER);
        fps.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(3)});
        String current=currentFrameRate();
        if(!"auto".equals(current))fps.setText(current);
        fps.setSelectAllOnFocus(true);
        AlertDialog dialog=sessionOptions(new AlertDialog.Builder(this).setTitle("帧率上限").setView(content)
                .setNegativeButton("取消",null).setPositiveButton("应用",null),same);
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!same.getAsBoolean()){dialog.dismiss();return;}
            String value=fps.getText().toString().trim();
            if(!value.isEmpty()){
                if(!value.matches("[1-9][0-9]{0,2}")||Integer.parseInt(value)>120){
                    fps.setError("请输入 1–120 的整数");return;
                }
                boolean classic=value.matches("5|10|15");
                boolean extended=supports("extended_frame_rate")&&value.matches("24|30|45|60");
                if(!supports("custom_frame_rate")&&!classic&&!extended){
                    fps.setError("对端版本不支持此帧率");return;
                }
            }
            dialog.dismiss();
            emit("frameRate",session,value.isEmpty()?"auto":value,false);
        });
    }
    private int currentVideoBitrate(){
        return obj(extra(),"view").optInt("bitrate");
    }
    private void chooseVideoBitrate(){
        final long session=controlId,connection=seenSid;
        BooleanSupplier same=()->seenSid==connection&&videoSession(session)&&supports("desktop")&&supports("video_bitrate");
        if(!same.getAsBoolean())return;
        LinearLayout content=stack(false);content.setPadding(dp(24),0,dp(24),0);
        EditText limit=field(content,"1000–50000 kbps（留空为自动）",false);
        limit.setInputType(InputType.TYPE_CLASS_NUMBER);
        limit.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(5)});
        if(currentVideoBitrate()!=0)limit.setText(Integer.toString(currentVideoBitrate()));
        limit.setSelectAllOnFocus(true);
        AlertDialog dialog=sessionOptions(new AlertDialog.Builder(this).setTitle("JPEG 码率上限").setView(content)
                .setNegativeButton("取消",null).setPositiveButton("应用",null),same);
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            if(!same.getAsBoolean()){dialog.dismiss();return;}
            String value=limit.getText().toString().trim();
            if(!value.isEmpty()&&(!value.matches("[1-9][0-9]{3,4}")||Integer.parseInt(value)>50000)){
                limit.setError("请输入 1000–50000 的整数");return;
            }
            dialog.dismiss();
            emit("bitrate",session,value.isEmpty()?"auto":value,false);
        });
    }
    private static final String[] RESOLUTIONS={"auto","480","720","1080"};
    private static final String[] RESOLUTION_LABELS={"自动","480p","720p","1080p"};
    private int resolutionIndex(){
        String value=obj(extra(),"view").optString("resolution","auto");
        for(int i=0;i<RESOLUTIONS.length;i++)if(RESOLUTIONS[i].equals(value))return i;
        return 0;
    }
    private void chooseResolution(){
        final long session=controlId,connection=seenSid;
        BooleanSupplier same=()->seenSid==connection&&videoSession(session)&&supports("desktop")&&supports("resolution");
        if(!same.getAsBoolean())return;
        AlertDialog dialog=sessionOptions(new AlertDialog.Builder(this).setTitle("发送分辨率")
                .setSingleChoiceItems(RESOLUTION_LABELS,resolutionIndex(),(d,i)->{
                    d.dismiss();
                    if(i>=0&&i<RESOLUTIONS.length&&same.getAsBoolean())emit("resolution",session,RESOLUTIONS[i],false);
                }).setNegativeButton("关闭",null),same);
        if(dialog.getListView()!=null)dialog.getListView().setFilterTouchesWhenObscured(true);
    }
    private void choosePictureMode(){
        final long session=controlId,connection=seenSid;
        if(!videoSession(session)||!supports("picture_mode"))return;
        BooleanSupplier same=()->seenSid==connection&&videoSession(session)&&supports("picture_mode");
        AlertDialog dialog=sessionOptions(new AlertDialog.Builder(this).setTitle("画面传输")
                    .setSingleChoiceItems(new String[]{"截图 · 仅点按","流式 · MJPEG"},snapshotMode()?0:1,(d,i)->{
                        d.dismiss();
                        if(same.getAsBoolean()&&i>=0&&i<2){
                            desktop.resetTouch();
                            emit("pictureMode",session,i==0?"snapshot":"stream",false);
                        }
                    }).setNegativeButton("关闭",null),same);
        if(dialog.getListView()!=null)dialog.getListView().setFilterTouchesWhenObscured(true);
    }
    private void remoteTools(){
        final long session=controlId;
        final long connection=seenSid;
        if(!videoSession(session))return;
        ArrayList<CharSequence> labels=new ArrayList<>();
        ArrayList<Runnable> actions=new ArrayList<>();
        labels.add("画面适应屏幕");actions.add(desktop::resetZoom);
        labels.add("按原始像素显示 · 双指拖动画面");actions.add(desktop::showNativePixels);
        labels.add(videoStatsShown?"隐藏接收统计":"显示接收统计");actions.add(this::toggleVideoStats);
        labels.add("快捷键");actions.add(this::shortcuts);
        if(supports("picture_mode")){
            labels.add(snapshotMode()?"传输 · 截图点按":"传输 · 流式 MJPEG");actions.add(this::choosePictureMode);
        }
        if(supports("frame_rate")){
            String ceiling=currentFrameRate();
            labels.add("帧率上限 · "+("auto".equals(ceiling)?"自动":ceiling+" fps"));actions.add(this::chooseFrameRate);
        }
        if(supports("desktop")){
            labels.add("画质");actions.add(this::chooseQuality);
            if(supports("video_bitrate")){
                int kbps=currentVideoBitrate();
                labels.add("码率上限 · "+(kbps==0?"自动":kbps+" kbps"));actions.add(this::chooseVideoBitrate);
            }
            if(supports("resolution")){
                labels.add("分辨率 · "+RESOLUTION_LABELS[resolutionIndex()]);actions.add(this::chooseResolution);
            }
            if(arr(obj(extra(),"view"),"displays").length()>1){
                labels.add("切换远程屏幕");actions.add(this::chooseDisplay);
            }
        }
        AlertDialog dialog=sessionOptions(new AlertDialog.Builder(this).setTitle("远控工具")
                        .setItems(labels.toArray(new CharSequence[0]),(d,idx)->{
                            handler.post(()->{if(seenSid==connection&&videoSession(session))actions.get(idx).run();});
                        }).setNegativeButton("关闭",null),()->videoSession(session)&&seenSid==connection);
        if(dialog.getListView()!=null)dialog.getListView().setFilterTouchesWhenObscured(true);
    }
    private void toggleVideoStats(){
        if(!videoSession(controlId))return;
        videoStatsShown=!videoStatsShown;
        show(videoStats,videoStatsShown);
        refreshVideoStats();
    }
    private void refreshVideoStats(){
        if(!videoStatsShown||videoStats==null||desktop==null)return;
        String route=link.optString("route");
        String ping=link.isNull("round_trip_ms")?"":" · "+link.optInt("round_trip_ms")+" ms 往返";
        set(videoStats,(route.isEmpty()?"当前连接":route)+ping+" · "+desktop.metricsText());
    }
    private void chooseDisplay(){
        if(!foreground||closing||!showVideo||controlId<=0||requestSid!=seenSid||!supports("desktop"))return;
        final long activeId=controlId;
        JSONObject view=obj(extra(),"view");
        JSONArray displays=arr(view,"displays");
        if(displays.length()<=1)return;
        final int current=view.optInt("current",0);
        final String snapshot=displays.toString();
        CharSequence[] labels=new CharSequence[displays.length()];
        for(int i=0;i<displays.length();i++){
            String name=displays.optString(i,"屏幕 "+(i+1));
            labels[i]=(i==current?"✓  ":"")+name;
        }
        AlertDialog.Builder b=new AlertDialog.Builder(this)
                .setTitle("切换远程屏幕")
                .setItems(labels,(d,slot)->{
                    if(slot==current)return;
                    if(!foreground||closing||!showVideo||controlId!=activeId
                            ||requestSid!=seenSid||!supports("desktop"))return;
                    JSONObject latest=obj(extra(),"view");
                    if(slot<0||slot>=arr(latest,"displays").length()||slot==latest.optInt("current",0))return;
                    emit("switchDisplay",activeId,String.valueOf(slot),false);
                    beginSwitch(activeId);
                })
                .setNegativeButton("取消",null);
        AlertDialog dialog=sessionOptions(b,()->foreground&&page==2&&showVideo&&controlId==activeId
                &&requestSid==seenSid&&supports("desktop")
                &&arr(obj(extra(),"view"),"displays").length()>1
                &&snapshot.equals(arr(obj(extra(),"view"),"displays").toString())
                &&obj(extra(),"view").optInt("current",0)==current);
        ListView list=dialog.getListView();
        if(list!=null)list.setFilterTouchesWhenObscured(true);
    }
    private static boolean validUnicode(String s){
        if(s.isEmpty()||s.length()>256)return false;
        for(int i=0;i<s.length();i++){
            char c=s.charAt(i);
            if(Character.isISOControl(c)||c=='\u2028'||c=='\u2029')return false;
            if(Character.isHighSurrogate(c)){
                if(++i>=s.length()||!Character.isLowSurrogate(s.charAt(i)))return false;
            }else if(Character.isLowSurrogate(c))return false;
        }
        return true;
    }
    private void sendDirectText(){
        if(!foreground||closing||!showVideo||!supports("desktop"))return;
        if(!controlling()){toast("请等待远程画面就绪后再发送输入");return;}
        String s=directText.getText().toString();
        if(!validUnicode(s)){toast("请输入 1–256 个字符的单行文字");return;}
        try{
            event(new JSONObject().put("unicode",s).toString());
            directText.getText().clear();
        }catch(JSONException e){toast("文字格式不可用");}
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
    private void buildTouchpad(LinearLayout home){
        // Keep a finger on the button rail and move a different finger on the pad.
        padDock=new LinearLayout(this){
            @Override public boolean dispatchTouchEvent(MotionEvent e){
                int action=e.getActionMasked();
                ViewParent parent=getParent();
                if(parent!=null&&action==MotionEvent.ACTION_DOWN)parent.requestDisallowInterceptTouchEvent(true);
                boolean accepted=super.dispatchTouchEvent(e);
                if(parent!=null&&(!accepted||action==MotionEvent.ACTION_UP||action==MotionEvent.ACTION_CANCEL))
                    parent.requestDisallowInterceptTouchEvent(false);
                return accepted;
            }
        };
        padDock.setOrientation(LinearLayout.VERTICAL);
        padDock.setMotionEventSplittingEnabled(true);
        home.addView(padDock,lp(FULL,WRAP));
        pad=new Trackpad(this,new TouchpadGestures.Output(){
            public void move(int dx,int dy){event("{\"move\":{\"dx\":"+dx+",\"dy\":"+dy+"}}");}
            public void wheel(int delta,boolean horizontal){
                event("{\"wheel\":{\"horizontal\":"+horizontal+",\"delta\":"+delta+"}}");
            }
            public void button(TouchpadGestures.Button which,boolean down){mouse(which.wire,down);}
        });
        pad.setBackground(panel(MINT,15,LINE));pad.setAccent(SEA);
        padDock.addView(pad,lp(FULL,dp(PAD_HEIGHT)));
        LinearLayout rail=row(padDock,6);
        rail.setMotionEventSplittingEnabled(true);
        addPadButton(rail,"左键",TouchpadGestures.Button.LEFT);
        addPadButton(rail,"中键",TouchpadGestures.Button.MIDDLE);
        addPadButton(rail,"右键",TouchpadGestures.Button.RIGHT);
    }
    private void addPadButton(LinearLayout rail,String label,TouchpadGestures.Button which){
        TextView button=cell(rail,label,false,()->pad.click(which)); // accessibility / keyboard click
        padButtons[which.ordinal()]=button;
        button.setOnTouchListener((v,e)->{
            switch(e.getActionMasked()){
                case MotionEvent.ACTION_DOWN:
                    v.setPressed(controlling()&&pad.press(which));
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    pad.release(which);
                    v.setPressed(false);
                    break;
            }
            return true;
        });
    }
    private void remotePage(LinearLayout p){
        LinearLayout status=card(p);
        heading(status,"遥控 Windows 电脑");
        LinearLayout choices=row(status,12);
        viewMode=cell(choices,"看画面",true,()->chooseRemote(true));
        padMode=cell(choices,"仅键鼠",false,()->chooseRemote(false));
        remoteHint=line(status,"",10);
        request=action(status,"开始远控",true,this::remoteAction);
        controls=stack(false);add(p,controls,0);
        LinearLayout touch=card(controls);
        displaySlot=stack(false);add(touch,displaySlot,0);
        desktop=new DesktopSurface(this,new DesktopSurface.Output(){
            public void point(int x,int y){event("{\"point\":{\"x\":"+x+",\"y\":"+y+"}}");}
            public void click(int x,int y,String which){
                event("{\"click\":{\"x\":"+x+",\"y\":"+y+",\"button\":\""+which+"\"}}");
            }
            public void button(String which,boolean down){mouse(which,down);}
            public void wheel(int delta){event("{\"wheel\":{\"delta\":"+delta+",\"horizontal\":false}}");}
            public void rate(String status){if(rateLabel!=null)set(rateLabel,status);refreshVideoStats();}
            public void lost(){
                stopRemote();toast("未收到有效的电脑画面，已停止遥控");
            }
        });
        displaySlot.addView(desktop,lp(FULL,WRAP));
        expandButton=action(touch,"进入远控工作台",true,()->expand(true));
        LinearLayout padArea=stack(false);add(touch,padArea,0);padTools=padArea;
        padHome=stack(false);add(padArea,padHome,0);
        buildTouchpad(padHome);
        line(padArea,"双击第二下按住拖动。双指轻点右键、上下左右滚动，三指轻点中键。下方鼠标键可按住，同时滑动触控板。",9);
        action(padArea,"横屏触控板",true,()->widePad(true));
        LinearLayout shortcuts=row(padArea,10);
        cell(shortcuts,"Ctrl+C",false,()->ctrl('C'));
        cell(shortcuts,"Ctrl+V",false,()->ctrl('V'));
        cell(shortcuts,"Ctrl+Z",false,()->ctrl('Z'));
        LinearLayout moreShortcuts=row(padArea,8);
        TextView[] compact={
                cell(moreShortcuts,"Ctrl+A",false,()->ctrl('A')),
                cell(moreShortcuts,"Ctrl+X",false,()->ctrl('X')),
                cell(moreShortcuts,"Alt+Tab",false,()->{key(164,true);press(9);key(164,false);}),
                cell(moreShortcuts,"F5",false,()->press(116))
        };
        for(TextView btn:compact)btn.setPadding(dp(2),dp(6),dp(2),dp(6));
        mode=action(padArea,"展开键盘",true,()->{
            boolean open=keyboard.getVisibility()!=View.VISIBLE;
            show(keyboard,open);set(mode,open?"收起键盘":"展开键盘");
            if(open)keyboard.post(()->keyboard.requestRectangleOnScreen(
                    new Rect(0,0,keyboard.getWidth(),keyboard.getHeight()),false));
        });
        keyboard=stack(false);add(padArea,keyboard,5);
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
        heading(host,"从电脑查看手机");
        hostAccess=action(host,"远程触控设置",false,this::hostSettings);
    }
    private void hostSettings(){
        if(model.optJSONObject("sharing")!=null)return;
        showOptions(new AlertDialog.Builder(this).setTitle("远程触控")
                .setMessage("启用「连屿 · 远程触控」无障碍服务以允许电脑点击和滑动。")
                .setNegativeButton("取消",null)
                .setPositiveButton("打开设置",(d,w)->PhoneHost.settings(this)));
    }
    private void lesson(LinearLayout p,int figure,String heading,String instructions){
        LinearLayout c=card(p),r=row(c,0);
        r.addView(title(heading,17,INK,true),new LinearLayout.LayoutParams(0,WRAP,1));
        r.addView(new IslandArt(this,figure,palette),lp(dp(88),dp(60)));
        TextView hint=line(c,instructions,5);hint.setLineSpacing(dp(5),1);
    }
    private void guidePage(LinearLayout p){
        lesson(p,IslandArt.PAIR,"01  直连",
                "支持 Tailscale、ZeroTier 与局域网 IP（端口 47830）。\n接收方确认一次后，本次连接拥有全部权限；也可用对方设置的密码直连。");
        lesson(p,IslandArt.FILES,"02  文件与剪贴板",
                "「互传」选文件发送；已连接可直接接收与取件。\n剪贴板开启后自动同步。");
        lesson(p,IslandArt.REMOTE,"03  遥控与投屏",
                "「遥控」查看电脑屏幕或切换触控板。\n电脑查看手机时确认系统投屏即可。");
        lesson(p,IslandArt.PAIR,"04  自建中继",
                "跨网无法直连时使用中继地址、密钥与 9 位设备 ID。");
        action(p,"添加桌面小组件",true,()->BridgeService.pin(this));
        line(p,"连屿",14).setGravity(Gravity.CENTER);
    }
    private void refresh(){
        try{
            if(BridgeService.exited()){
                closing=true;finishAndRemoveTask();return;
            }
            String failure=BridgeService.failure();
            if(!failure.isEmpty()){serviceFailed(failure);return;}
            String data=BridgeService.snapshot();
            if(data==null||data.equals(lastSnapshot)&&!(awaitingRemote>0&&SystemClock.uptimeMillis()>=awaitingRemote))return;
            JSONObject next=new JSONObject(data);
            if(next.optJSONObject("link")==null)return;
            lastSnapshot=data;model=next;link=obj(model,"link");clip=obj(model,"clip");
            long sid=model.optLong("sid");
            if(seenSid!=sid){
                if(seenSid>=0)text.setText("");
                clearChat();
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
        JSONObject book=obj(model,"book");
        String bookError=book.optString("error");
        set(bookStatus,bookError.isEmpty()?arr(book,"entries").length()+" 个收藏":bookError);
        enable(bookOpen,model.has("book"));
        boolean udp=!model.isNull("udp_stun");
        set(udpStatus,udp?"STUN："+model.optString("udp_stun"):"");
        show(udpStatus,udp);
        set(udpAction,udp?"修改 STUN":"配置 STUN");enable(udpAction,idle);
        show(udpOff,udp);enable(udpOff,idle);
        if(!idle&&accountDialog!=null)accountDialog.dismiss();
        JSONObject login=obj(model,"account");
        String user=login.optString("user");
        boolean accountBusy=login.optBoolean("busy"), signedIn=!user.isEmpty();
        String loginStatus=login.optString("status");
        set(accountStatus,(signedIn?user+" · "+login.optString("origin"):"")+
                (loginStatus.isEmpty()?"":(signedIn?"\n":"")+loginStatus));
        show(accountStatus,signedIn||!loginStatus.isEmpty());
        set(accountAction,signedIn?"退出账号":"登录自建账号");
        enable(accountAction,!accountBusy&&(signedIn||idle));
        show(accountCheck,signedIn);enable(accountCheck,!accountBusy);
        String peer=link.optString("peer");
        JSONObject cfg=obj(model,"config");
        set(local,cfg.optString("name","我的手机"));
        String own=model.optString("device_id");
        set(deviceId,own.isEmpty()?"":"ID  "+own);
        String hostPw=cfg.optString("password","");
        set(hostPasswordBtn,"本机连接密码："+(hostPw.isEmpty()?"未设（手动授权）":"已设"));
        enable(hostPasswordBtn,idle);
        String secret=link.optString("invite");
        boolean waiting=foreground&&"dial".equals(phase())&&!secret.isEmpty();
        set(invitation,waiting?"ID   "+link.optString("room")+"\n临时密码   "+secret:"");
        show(invitation,waiting);
        enable(appearance,model.optJSONObject("sharing")==null);
        String state=ready?"已连接":idle?"未连接":"连接中";
        boolean changed=!TextUtils.equals(pill.getText(),state);
        set(pill,state);if(changed&&foreground)enter(pill,0,-4);
        set(heroTitle,ready?peer:idle?cfg.optString("name","连屿"):
                "awaitApproval".equals(phase())?"等待对方授权":"approve".equals(phase())?"收到连接请求":
                "中继".equals(link.optString("route"))?"连接中继":"连接中");
        set(heroNote,ready?(link.optString("route")+(link.optBoolean("trusted")?" · 全部权限":link.optBoolean("encrypted")?" · 已加密":"")):
                idle?"":link.optString("addr")+
                ("awaitApproval".equals(phase())?" · 验证码 "+link.optString("code"):""));
        String err=idle?model.optString("last_error"):"";
        if(err.isEmpty())err=model.optString("listen_error");
        if(err.isEmpty())err=model.optString("discovery_error");
        set(warnings,err);show(warnings,!err.isEmpty());
        show(heroNote,!idle);
        set(connectedActions,idle?"附近设备":ready?"已连接":"连接中");
        show(deviceAction,!idle);set(deviceAction,ready?"断开连接":"取消连接");
        JSONArray nics=arr(model,"nics");
        String nk=nics.toString();
        if(!nicKey.equals(nk)){
            nicKey=nk;nicList.removeAllViews();
            for(int k=0;k<nics.length();k++){
                JSONObject n=nics.optJSONObject(k);if(n==null)continue;
                String chipIp=n.optString("ip"),chipRoute=n.optString("route");
                TextView chip=title(chipRoute+"  ·  "+chipIp,13,INK,false);
                chip.setTypeface(Typeface.MONOSPACE,Typeface.NORMAL);
                chip.setBackground(panel(BG,10,LINE));
                chip.setPadding(dp(11),dp(7),dp(11),dp(7));
                chip.setOnClickListener(v->{
                    getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("IP",chipIp));
                    toast("已复制 "+chipIp);
                });
                add(nicList,chip,k==0?0:6);
            }
        }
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
            }else if(peers.length()==0)line(nearby,"未发现设备",6);
            else for(int k=0;k<peers.length();k++){
                JSONObject pc=peers.optJSONObject(k);if(pc==null)continue;
                String dest=pc.optString("ip");LinearLayout r=row(nearby,10);
                TextView info=title(pc.optString("name")+"\n"+pc.optString("route")+" · "+dest,14,INK,false);
                r.addView(info,new LinearLayout.LayoutParams(0,WRAP,1));
                r.addView(button("收藏",false,()->editBook(0,pc.optString("name"),"",dest,"","")),lp(dp(61),dp(46)));
                LinearLayout.LayoutParams dialSize=lp(dp(61),dp(46));dialSize.leftMargin=dp(8);
                r.addView(button("连接",false,()->dial(dest)),dialSize);
            }
        }
        boolean hasRtc=model.has("rtc_enabled"),rtc=model.optBoolean("rtc_enabled");
        show(rtcToggle,hasRtc);
        set(rtcToggle,rtc?"WebRTC 直连：开":"WebRTC 直连：关");
        enable(rtcToggle,idle);
        if(!idle&&relayPanel.getVisibility()==View.VISIBLE){
            show(relayPanel,false);set(relayToggle,"使用自建中继");clearCredentials();
        }
        show(relayToggle,idle);
        JSONArray files=arr(model,"queue");
        boolean busy=model.optJSONObject("outgoing")!=null || model.optBoolean("packing");
        boolean published=extra().optLong("published")!=0;
        set(queue,files.length()==0?"选择手机里的文件，接收方确认后传输。":brief(files,6));
        enable(pick,!busy&&!published);enable(send,!busy&&!published&&ready&&files.length()>0);
        set(send,published?"已共享，撤回后可发送全部":ready?"发送"+(files.length()>0?" "+files.length()+" 项":""):"请先连接");
        show(clear,files.length()>0&&!busy&&!published);enable(clear,!busy&&!published);
        showProgress("outgoing",upload,upBar,endUpload);
        showProgress("incoming",download,downBar,endDownload);
        renderShelf();
        renderChat();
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
        if(optionsDialog!=null&&optionsValid!=null&&!optionsValid.getAsBoolean())dismissOptions();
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
        long shareId=share==null?0:share.optLong("id");
        boolean switchingOld=switchingFrom>0&&shareId==switchingFrom&&SystemClock.uptimeMillis()<awaitingRemote;
        if((share!=null&&!switchingOld)||!ready||SystemClock.uptimeMillis()>=awaitingRemote){
            awaitingRemote=0;switchingFrom=0;
        }
        boolean local=requestSid>=0&&requestSid==seenSid&&ready&&foreground&&page==2;
        // After Activity recreation or late approval, never adopt an orphaned session.
        if(ready&&("view".equals(side)||"mobile".equals(side))&&!local)
            BridgeService.send("stop",shareId,"",false);
        boolean asking=local&&(awaitingRemote>0||"asking".equals(phase));
        boolean allowed=local&&!switchingOld&&"sending".equals(phase)&&(showVideo?"view":"mobile").equals(side);
        long current=allowed?shareId:0;
        if(current<=0&&controlId>0){
            if(asking)resetRemoteViews();
            else clearRemote();
        }
        if(share==null&&!asking)requestSid=-1;
        boolean live=current>0;
        if(live&&controlId!=current){
            resetPad();setShift(false);controlId=current;
            if(showVideo){
                set(rateLabel,"等待首帧");
                desktop.watch(seenSid,current);
                expand(true);
            }
            panes[2].post(()->panes[2].scrollTo(0,0));
        }
        if(live&&showVideo){
            desktop.setSnapshot(snapshotMode());
            enable(touchModeButton,!snapshotMode());
            set(touchModeButton,snapshotMode()?"仅点按":desktop.mouseMode()?"鼠标":"触屏");
        }
        boolean unlocked=share==null&&!asking;
        styleMode(viewMode,showVideo,unlocked);styleMode(padMode,!showVideo,unlocked);
        show(controls,live);show(hostAccess,unlocked);show(displaySlot,showVideo);
        show(padTools,!showVideo);show(expandButton,showVideo);
        enable(typeButton,supports("desktop"));
        set(largeTitle,peer.isEmpty()?"远控工作台":peer);
        set(padTitle,peer.isEmpty()?"横屏触控板":peer+" · 触控板");
        show(request,!host);
        enable(request,live||asking||unlocked&&!link.optBoolean("mobile"));
        set(request,live?"结束遥控":asking?"取消请求":!ready?"先连接电脑":showVideo?"开始远控":"开始键鼠控制");
        set(remoteHint,host?"手机正在处理投屏请求或共享画面。停止后才能遥控电脑。":
                live?"正在控制 "+peer+" · 离开本页即停止":asking?(link.optBoolean("trusted")?"正在启用远控…":"请在电脑上同意本次控制"):
                link.optBoolean("mobile")?"遥控需要连接 Windows 电脑。":
                showVideo?"查看并操作电脑屏幕。画面与键鼠始终加密。":"请看着电脑屏幕操作，不传输画面。");
    }
    private void askHost(long sid,long id){
        String key="host:"+sid+":"+id;
        if(key.equals(modalKey))return;
        dismissPrompt();
        if(PhoneHost.active(sid,id))return;
        dismissOptions();dismissBook();
        modalKey=key;
        boolean control=PhoneHost.canControl(this);
        if(link.optBoolean("trusted")){
            // System projection consent and, when enabled, the local app scope are still required.
            if(foreground)PhoneHost.request(this,sid,id,control);
            else modalKey="";
            return;
        }
        String who=link.optString("peer")+"  ·  "+link.optString("addr");
        AlertDialog.Builder dialog=new AlertDialog.Builder(this)
                .setTitle("共享手机屏幕？")
                .setMessage(who)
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
        boolean approve="approve".equals(phase());
        boolean verify=(approve||"verify".equals(phase()))&&!link.optBoolean("confirmed");
        boolean offer=ready()&&incoming!=null&&"wait".equals(incoming.optString("phase"));
        JSONObject pick=!verify&&!offer&&ready()?extra().optJSONObject("pick"):null;
        if(pick!=null){
            long pickId=pick.optLong("id");
            int slot=pick.optInt("slot",-1);
            JSONObject item=slot>=0?arr(model,"queue").optJSONObject(slot):null;
            if(pickId<=0||item==null){
                if(pickId>0)emit("answerFetch",pickId,"",false);
                dismissPrompt();return;
            }
            String key=seenSid+":pick:"+pickId+(host?":projection":"");
            if(key.equals(modalKey))return;
            dismissPrompt();dismissOptions();dismissBook();
            if(requestSid>=0)stopRemote();
            modalKey=key;
            String content=link.optString("peer")+" · "+item.optString("name")+" · "+bytes(item.optLong("size"));
            AlertDialog.Builder dialog=new AlertDialog.Builder(this)
                    .setTitle("对方申请取件？")
                    .setMessage(content).setCancelable(false)
                    .setNegativeButton("拒绝",(d,b)->{
                        if(key.equals(modalKey))emit("answerFetch",pickId,"",false);
                    })
                    .setPositiveButton("同意发送",(d,b)->{
                        if(key.equals(modalKey))emit("answerFetch",pickId,"",true);
                    });
            if(host)dialog.setNeutralButton("停止投屏",(d,b)->stopHost());
            prompt=dialog.create();
            Window w=prompt.getWindow();
            if(w!=null)w.addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            prompt.show();
            Button yes=prompt.getButton(AlertDialog.BUTTON_POSITIVE);
            if(yes!=null)yes.setFilterTouchesWhenObscured(true);
            return;
        }
        long id=offer?incoming.optLong("id"):0;
        String key=!verify&&!offer?"":seenSid+":"+(verify?"pair":id)+(host?":projection":"");
        if(key.equals(modalKey))return;
        dismissPrompt();if(key.isEmpty())return;
        dismissOptions();dismissBook();
        if(requestSid>=0)stopRemote();
        modalKey=key;
        String peer=link.optString("peer");
        String trust=link.optBoolean("encrypted")?"文件内容已加密。":"文件内容明文传输，仅在可信网络使用。";
        String content=verify?peer+"  ·  "+link.optString("addr")+"\n\n"+link.optString("code")+(approve?"\n\n仅同意你认识的设备。允许后可互相远控和传文件，剪贴板也会默认开启；断开即失效。":""):
                peer+"  ·  "+bytes(incoming.optLong("total"))+"\n\n"+brief(arr(incoming,"items"),64);
        AlertDialog.Builder dialog=new AlertDialog.Builder(this)
                .setTitle(approve?"允许连接？":verify?"核对验证码":"接收文件？")
                .setMessage(content).setCancelable(false)
                .setNegativeButton(verify?"断开":"拒绝",(d,b)->{
                    if(key.equals(modalKey))emit(verify?"quit":"reply",id,"",false);
                })
                .setPositiveButton(approve?"允许本次连接":verify?"一致，确认连接":"接收",(d,b)->{
                    if(key.equals(modalKey))emit(verify?"confirm":"reply",id,"",true);
                });
        if(host)dialog.setNeutralButton("停止投屏",(d,b)->stopHost());
        prompt=dialog.show();
    }
}

