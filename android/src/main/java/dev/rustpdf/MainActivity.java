package dev.rustpdf;

import android.app.*;
import androidx.recyclerview.widget.*;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;
import android.content.*;
import android.database.Cursor;
import android.graphics.*;
import android.graphics.drawable.*;
import android.net.Uri;
import android.os.*;
import android.provider.OpenableColumns;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;

public final class MainActivity extends androidx.activity.ComponentActivity {
    private final ExecutorService io = Executors.newSingleThreadExecutor();
    private final ArrayList<File> files = new ArrayList<>();
    private final ArrayList<String> names = new ArrayList<>();
    private final ArrayList<Supplier<String>> fields = new ArrayList<>();
    private LinearLayout root, body, list;
    private Button add, action;
    private ProgressBar progress;
    private Tool tool;
    private File folder, output;
    private PageView preview;
    private ReadingHistory history;
    private ReadingHistory.Entry reading;
    private Uri readerUri;
    private PageScrubber scrubber;
    private final Runnable checkpoint=this::saveReading;

    private void saveReading() {
        root.removeCallbacks(checkpoint);
        if(reading!=null && preview!=null) {
            preview.remember(reading);
            history.save();
        }
    }
    private int page;
    private TextView position;
    private boolean running, bound;
    private Messenger service;
    private Message pending;
    private int sequence;

    private int dp(int n) { return Math.round(n*getResources().getDisplayMetrics().density); }
    private LinearLayout column() {
        LinearLayout v = new LinearLayout(this);
        v.setOrientation(LinearLayout.VERTICAL);
        return v;
    }
    private LinearLayout row() {
        LinearLayout v = new LinearLayout(this);
        v.setGravity(Gravity.CENTER_VERTICAL);
        return v;
    }
    private void fill(LinearLayout row, View view) {
        row.addView(view,new LinearLayout.LayoutParams(0,-2,1));
    }
    private TextView label(String text, int size, int color) {
        TextView v = new TextView(this);
        v.setText(text);
        v.setTextColor(color);
        v.setTextSize(size);
        if (size>=18) v.setTypeface(Typeface.DEFAULT_BOLD);
        v.setPadding(dp(6),dp(8),dp(6),dp(8));
        return v;
    }
    private Button button(String title, boolean primary, Runnable click) {
        Button b = new Button(this);
        b.setText(title);
        b.setStateListAnimator(null);
        b.setAllCaps(false);
        b.setTypeface(Typeface.DEFAULT_BOLD);
        b.setTextSize(15);
        b.setTextColor(primary ? Color.WHITE : ACCENT);
        b.setMinHeight(dp(52));
        b.setMinimumHeight(dp(52));
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setPadding(dp(12),dp(9),dp(12),dp(9));
        GradientDrawable shape = new GradientDrawable();
        shape.setCornerRadius(dp(17));
        shape.setColor(primary ? PRIMARY : CARD);
        b.setBackground(new RippleDrawable(android.content.res.ColorStateList.valueOf(0x3383bba8),shape,null));
        b.setOnClickListener(v -> { if (!running) click.run(); });
        return b;
    }
    private void gap(LinearLayout parent) { parent.addView(new Space(this),-1,dp(8)); }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        com.tom_roush.pdfbox.android.PDFBoxResourceLoader.init(getApplicationContext());
        previews=new Previews(this);
        history=new ReadingHistory(this,io);
        preferences=getSharedPreferences("appearance",MODE_PRIVATE);
        night=preferences.getBoolean("night",(getResources().getConfiguration().uiMode & 48)==32);
        root=column();
        palette();
        root.setOnApplyWindowInsetsListener((v,insets)->{
            keyboard=Build.VERSION.SDK_INT>=30?insets.isVisible(WindowInsets.Type.ime())
                    :insets.getSystemWindowInsetBottom()>dp(100);
            if (bottomBar!=null) bottomBar.setVisibility(keyboard?View.GONE:View.VISIBLE);
            if (preview!=null) {
                v.setPadding(insets.getSystemWindowInsetLeft(),insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(),insets.getSystemWindowInsetBottom());
                return insets;
            }
            int side=Math.max(dp(16),(getResources().getDisplayMetrics().widthPixels-dp(800))/2);
            v.setPadding(side+insets.getSystemWindowInsetLeft(),dp(8)+insets.getSystemWindowInsetTop(),
                    side+insets.getSystemWindowInsetRight(),dp(10)+insets.getSystemWindowInsetBottom());
            return insets;
        });
        setContentView(root);
        getOnBackPressedDispatcher().addCallback(this,new androidx.activity.OnBackPressedCallback(true) {
            @Override public void handleOnBackPressed() { navigateBack(); }
        });
        // Remove abandoned private workspaces after an interrupted process.
        File[] old = getCacheDir().listFiles(f -> f.getName().startsWith("job-"));
        if (old != null) io.execute(() -> { for (File f : old) Engine.clear(f); });
        if(!incoming(getIntent()))home();
        if(Intent.ACTION_MAIN.equals(getIntent().getAction())) root.post(this::welcome);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if(Intent.ACTION_MAIN.equals(intent.getAction()))root.post(this::welcome);
        incoming(intent);
    }

    private boolean incoming(Intent intent) {
        Uri uri=intent.getData();
        if (!Intent.ACTION_VIEW.equals(intent.getAction()) || uri==null ||
                !"content".equals(uri.getScheme()) || !"application/pdf".equalsIgnoreCase(intent.resolveType(this))) return false;
        if (running) {Toast.makeText(this,"Finish the current operation first",Toast.LENGTH_SHORT).show();return true;}
        Runnable readIncoming=()->{
            if (sheet!=null) sheet.dismiss();
            releaseJob();
            exitReading();
            if(splash!=null)splash.cancel();
            cancelQuickPulse();
            bottomBar=null;
            root.removeAllViews();
            progress=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
            progress.setIndeterminate(true);
            progress.setIndeterminateTintList(android.content.res.ColorStateList.valueOf(ACCENT));
            root.addView(progress,-1,dp(4));
            external=true;
            directRead(uri);
        };
        if (tool==null || files.isEmpty()) readIncoming.run();
        else new AlertDialog.Builder(this).setMessage("Close the current document and open this PDF?")
            .setPositiveButton("Open",(d,i)->readIncoming.run()).setNegativeButton("Stay",null).show();
        return true;
    }

    private int tab, group;
    private String query="";
    private boolean night, quickRead;
    private SharedPreferences preferences;
    private int INK, ACCENT, PAPER, MUTED, CARD, LINE, SOFT, PRIMARY;
    private ScrollView scroll;
    private View bottomBar;
    private boolean keyboard;
    private int savedScroll;
    private static final int[] ICONS = {
        R.drawable.ic_book_open,R.drawable.ic_layout_grid,R.drawable.ic_files,R.drawable.ic_scissors,
        R.drawable.ic_file_output,R.drawable.ic_file_minus_2,R.drawable.ic_arrow_down_up,R.drawable.ic_rotate_cw,
        R.drawable.ic_panels_top_left,R.drawable.ic_images,R.drawable.ic_image_down,R.drawable.ic_file_image,
        R.drawable.ic_file_text,R.drawable.ic_droplet,R.drawable.ic_list_ordered,R.drawable.ic_layers,
        R.drawable.ic_pen_tool,R.drawable.ic_lock_keyhole,R.drawable.ic_lock_keyhole_open,R.drawable.ic_eraser,
        R.drawable.ic_layers_2,R.drawable.ic_shield_check,R.drawable.ic_shrink,R.drawable.ic_globe,R.drawable.ic_crop,
        R.drawable.ic_wrench,R.drawable.ic_git_compare_arrows,R.drawable.ic_file_pen_line,R.drawable.ic_bookmark,
        R.drawable.ic_maximize_2
    };

    private void palette() {
        INK=night?0xfff6f5ff:0xff1a1931;
        ACCENT=night?0xffc2b8ff:0xff5944d9;
        PRIMARY=night?0xff7054e1:0xff6146e5;
        PAPER=night?0xff10101b:0xfff6f6fc;
        CARD=night?0xff1e1e2e:Color.WHITE;
        LINE=night?0xff36364a:0xffe7e7f2;
        MUTED=night?0xffb5b5cd:0xff62637a;
        SOFT=night?0xff373052:0xffeeebff;
        root.setBackgroundColor(PAPER);
        getWindow().getDecorView().setSystemUiVisibility(night?0:
                View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR|View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        getWindow().setStatusBarColor(PAPER);
        getWindow().setNavigationBarColor(PAPER);
    }

    private GradientDrawable shape(int color,int radius,int stroke) {
        GradientDrawable d=new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radius));
        if (stroke!=0) d.setStroke(Math.max(1,dp(1)/2),stroke);
        return d;
    }

    private Drawable graphic(int id,int color,int size) {
        Drawable d=getDrawable(id).mutate();
        d.setTint(color);
        d.setBounds(0,0,dp(size),dp(size));
        return d;
    }

    private ImageView icon(int id,int color,int size) {
        ImageView v=new ImageView(this);
        v.setImageDrawable(graphic(id,color,size));
        v.setScaleType(ImageView.ScaleType.FIT_CENTER);
        return v;
    }

    private void tap(View v,Runnable run) {
        v.setForeground(new RippleDrawable(android.content.res.ColorStateList.valueOf(0x226e58ee),
                null,shape(Color.WHITE,18,0)));
        v.setOnClickListener(view->{ if (!running) run.run(); });
    }

    private ImageView control(int id,String description,Runnable click) {
        ImageView v=icon(id,INK,22);
        v.setPadding(dp(13),dp(13),dp(13),dp(13));
        v.setContentDescription(description);
        v.setLayoutParams(new LinearLayout.LayoutParams(dp(48),dp(48)));
        tap(v,click);
        return v;
    }

    private void reveal(View v) {
        if (!android.animation.ValueAnimator.areAnimatorsEnabled()) return;
        v.setAlpha(0.35f);
        v.setTranslationY(dp(9));
        v.animate().alpha(1).translationY(0).setDuration(190)
                .setInterpolator(new android.view.animation.DecelerateInterpolator()).start();
    }

    private TextView text(String s,int size,int color,boolean bold) {
        TextView v=label(s,size,color);
        v.setPadding(0,0,0,0);
        if (bold) v.setTypeface(Typeface.DEFAULT_BOLD);
        v.setIncludeFontPadding(false);
        return v;
    }

    private void space(LinearLayout parent,int size) {
        parent.addView(new Space(this),dp(size),dp(size));
    }

    private boolean favorite(Tool t) { return preferences.getBoolean("star_"+t.id(),false); }

    private ImageView star(Tool t) {
        ImageView v=control(R.drawable.ic_star,"",()->{});
        Runnable refresh=()->{
            boolean selected=favorite(t);
            v.setContentDescription((selected?"Unfavorite ":"Favorite ")+t.title);
            v.setImageTintList(android.content.res.ColorStateList.valueOf(selected?ACCENT:MUTED));
            v.setBackground(selected?shape(SOFT,20,0):null);
        };
        refresh.run();
        tap(v,()->{
            preferences.edit().putBoolean("star_"+t.id(),!favorite(t)).apply();
            refresh.run();
            if (tab==2 && tool==null) {home();return;}
            if (android.animation.ValueAnimator.areAnimatorsEnabled()) {
                v.setScaleX(.68f);v.setScaleY(.68f);
                v.animate().scaleX(1).scaleY(1).setDuration(210)
                        .setInterpolator(new android.view.animation.OvershootInterpolator()).start();
            }
        });
        return v;
    }

    private ImageView modeButton;
    private ThemeSplash splash;
    private boolean switchingMode;

    private void switchMode() {
        if (splash!=null) return;
        splash=ThemeSplash.capture(root,modeButton);
        night=!night;
        preferences.edit().putBoolean("night",night).apply();
        savedScroll=scroll.getScrollY();
        switchingMode=true;
        try {
            palette();
            home();
        } finally { switchingMode=false; }
        if (splash!=null) splash.start(root,()->splash=null);
    }

    private LinearLayout defaultRow;

    private ComponentName pdfHandler() {
        Intent pdf=new Intent(Intent.ACTION_VIEW).setDataAndType(
                Uri.parse("content://media/external/file/1"),"application/pdf");
        return pdf.resolveActivity(getPackageManager());
    }

    private void refreshDefaultRow() {
        if (defaultRow==null || tool!=null || tab!=0) return;
        ComponentName handler=pdfHandler();
        boolean selected=handler!=null && getPackageName().equals(handler.getPackageName());
        defaultRow.setVisibility(selected?View.GONE:View.VISIBLE);
    }

    @Override protected void onResume() {
        super.onResume();
        refreshDefaultRow();
    }

    @Override protected void onStart() {
        super.onStart();
        root.post(pollNews);
    }

    @Override protected void onStop() {
        root.removeCallbacks(pollNews);
        finishRemoval(false);
        saveReading();
        cancelQuickPulse();
        if (splash!=null) splash.cancel();
        super.onStop();
    }

    private void layout(String title) {
        announcementSlot=null;
        cancelQuickPulse();
        if (!switchingMode && splash!=null) splash.cancel();
        exitReading();
        root.requestApplyInsets();
        bottomBar=null;
        root.removeAllViews();
        LinearLayout header=row();
        if (tool==null) {
            if (tab==0) {
                ImageView logo=new ImageView(this);
                logo.setImageResource(R.drawable.brand);
                logo.setBackground(shape(PRIMARY,12,0));
                logo.setScaleType(ImageView.ScaleType.CENTER_CROP);
                header.addView(logo,dp(36),dp(36));
                space(header,10);
            }
            fill(header,text(title,24,INK,true));
            modeButton=control(night?R.drawable.ic_sun:R.drawable.ic_moon,
                    night?"Use light mode":"Use dark mode",this::switchMode);
            header.addView(modeButton);
            if (tab==0) header.addView(control(R.drawable.ic_search,"Search tools",()->section(1,true)));
        } else {
            header.addView(control(R.drawable.ic_arrow_left,"Back",this::navigateBack));
            fill(header,text(title,20,INK,true));
            header.addView(star(tool));
        }
        root.addView(header);
        progress=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
        progress.setIndeterminate(true);
        progress.setIndeterminateTintList(android.content.res.ColorStateList.valueOf(ACCENT));
        progress.setVisibility(View.INVISIBLE);
        root.addView(progress,-1,dp(8));
        body=column();
        scroll=new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.addView(body);
        root.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        if (!switchingMode) reveal(body);
    }

    private EditText search;
    private void section(int selected,boolean focus) {
        tab=selected;group=0;query="";savedScroll=0;
        home();
        if (focus) {
            search.requestFocus();
            search.post(()->{
                if (search!=null) getSystemService(android.view.inputmethod.InputMethodManager.class)
                        .showSoftInput(search,android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT);
            });
        }
    }

    private void home() {
        releaseJob();
        tool=null; quickRead=false; search=null;
        layout(new String[]{"RustPDF","All tools","Favorites"}[tab]);
        if (tab==0) dashboard(); else library();
        gap(root);
        View nav=tabs(tab,index->{if(index!=tab)section(index,false);});
        bottomBar=nav;
        nav.setVisibility(keyboard?View.GONE:View.VISIBLE);
        root.addView(nav);
        root.setFocusableInTouchMode(true);
        root.requestFocus();
        int y=savedScroll;
        ScrollView target=scroll;
        target.post(()->target.scrollTo(0,y));
        root.post(pollNews);
        if(available!=null)root.post(this::offerRelease);
        else if(tab==0 && StarReminder.due(preferences))root.post(this::offerStar);
    }

    @Override public void onConfigurationChanged(android.content.res.Configuration config) {
        if (splash!=null) splash.cancel();
        super.onConfigurationChanged(config);
        root.requestApplyInsets();
        if(sheet!=null && sheet.isShowing()) {
            Dialog current=sheet;
            root.post(()->{
                if(current.isShowing())current.getWindow().setLayout(
                        current.getWindow().getAttributes().gravity==Gravity.CENTER?Math.min(dp(432),root.getWidth()-dp(28)):Math.min(dp(700),root.getWidth()),current.getWindow().getAttributes().height);
            });
        } else if (tool==null && tab==0) {
            savedScroll=scroll.getScrollY();
            home();
        }
    }

    private void dashboard() {
        LinearLayout hero=row();
        GradientDrawable gradient=new GradientDrawable(GradientDrawable.Orientation.TL_BR,
                new int[]{0xff4326b6,0xff6950ed,0xff9075fc});
        gradient.setCornerRadius(dp(26));
        hero.setBackground(gradient);
        hero.setPadding(dp(20),dp(14),dp(4),dp(14));
        LinearLayout copy=column();
        copy.addView(text("PDF reader",23,Color.WHITE,true));
        space(copy,5);
        copy.addView(text("Read files offline",14,0xffefecff,false));
        space(copy,16);
        TextView open=text("Open PDF",14,0xff492abe,true);
        open.setBackground(shape(Color.WHITE,16,0));
        open.setPadding(dp(15),dp(10),dp(15),dp(10));
        open.setCompoundDrawables(null,null,graphic(R.drawable.ic_arrow_right,0xff492abe,17),null);
        open.setCompoundDrawablePadding(dp(9));
        open.setGravity(Gravity.CENTER);
        open.setMinHeight(dp(44));
        copy.addView(open,new LinearLayout.LayoutParams(-2,-2));
        hero.addView(copy,new LinearLayout.LayoutParams(0,-2,1.24f));
        CoverArt art=new CoverArt(this);
        hero.addView(art,new LinearLayout.LayoutParams(0,dp(128),1));
        tap(hero,()->directRead(null));
        body.addView(hero);
        announcementSlot=column();
        body.addView(announcementSlot);
        showAnnouncement();
        LinearLayout heading=row();
        fill(heading,text("Quick tools",19,INK,true));
        TextView all=text("View all",14,ACCENT,true);
        all.setCompoundDrawables(null,null,graphic(R.drawable.ic_chevron_right,ACCENT,16),null);
        all.setGravity(Gravity.CENTER);
        all.setPadding(dp(10),0,0,0);
        tap(all,()->section(1,false));
        heading.addView(all,-2,dp(52));
        body.addView(heading);
        Tool[] quick={Tool.MERGE,Tool.SPLIT,Tool.COMPRESS,Tool.IMAGES,Tool.SIGN,Tool.PROTECT};
        int width=getResources().getConfiguration().screenWidthDp;
        float scale=getResources().getConfiguration().fontScale;
        int cols=width>=680 && scale<=1.15f?6:(width<350 || scale>1.15f?2:3);
        for (int i=0;i<quick.length;i+=cols) {
            LinearLayout line=row();
            line.setBaselineAligned(false);
            for (int j=0;j<cols;j++) {
                Tool t=quick[i+j];
                if (j>0) space(line,9);
                LinearLayout tile=column();
                tile.setBackground(shape(CARD,18,LINE));
                tile.setGravity(Gravity.CENTER);
                tile.setPadding(dp(2),dp(12),dp(2),dp(10));
                ImageView badge=toolIcon(t,42,28);
                tile.addView(badge);
                space(tile,7);
                TextView name=text(t.title,13,INK,true);
                name.setGravity(Gravity.CENTER);
                if (scale>1.15f) name.setMinLines(2);
                tile.addView(name);
                tap(tile,()->quickOpen(t,badge));
                line.addView(tile,new LinearLayout.LayoutParams(0,-2,1));
            }
            body.addView(line);
            space(body,9);
        }
        space(body,8);
        LinearLayout recent=column();
        body.addView(recent);
        recentDocuments(recent);
        body.addView(text("More actions",19,INK,true));
        space(body,10);
        for (Tool t:new Tool[]{Tool.ORGANIZE,Tool.RENDER,Tool.NUMBERS,Tool.WATERMARK}) entry(body,t,false);
        menuRow(body,R.drawable.ic_settings,"Updates and announcements",this::newsSettings);
        defaultRow=column();
        menuRow(defaultRow,R.drawable.ic_settings,"Default PDF viewer",this::defaultViewer);
        body.addView(defaultRow);
        refreshDefaultRow();
        menuRow(body,R.drawable.ic_star,"Star RustPDF on GitHub",this::openRepository);
    }

    private void recentDocuments(LinearLayout recent) {
        recent.removeAllViews();
        if(history.entries.isEmpty())return;
        LinearLayout heading=row();
        fill(heading,text("Recent PDFs",19,INK,true));
        TextView clear=text("Clear all",14,ACCENT,true);
        clear.setGravity(Gravity.CENTER);
        clear.setPadding(dp(12),0,dp(12),0);
        tap(clear,()->removeRecent(recent,null));
        heading.addView(clear,-2,dp(48));
        recent.addView(heading);
        space(recent,4);
        for(ReadingHistory.Entry entry:history.entries) {
            LinearLayout item=row();
            item.setBackground(shape(CARD,16,LINE));
            item.setPadding(dp(12),dp(10),0,dp(10));
            ImageView cover=icon(R.drawable.ic_file_text,ACCENT,24);
            cover.setScaleType(ImageView.ScaleType.FIT_CENTER);
            item.addView(cover,dp(42),dp(56));
            io.execute(()->{
                Bitmap image=BitmapFactory.decodeFile(history.cover(entry).getPath());
                if(image!=null)cover.post(()->{
                    cover.setImageTintList(null);
                    cover.setImageBitmap(image);
                });
            });
            space(item,12);
            LinearLayout details=column();
            TextView title=text(entry.title,15,INK,true);
            title.setSingleLine();
            title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
            details.addView(title);
            space(details,3);
            details.addView(text("Page "+(entry.page+1)+" of "+entry.total,12,MUTED,false));
            fill(item,details);
            Runnable remove=()->removeRecent(recent,entry);
            item.addView(control(R.drawable.ic_x,"Remove "+entry.title+" from recents",remove));
            tap(item,()->directRead(entry.uri));
            SwipeRow swipe=new SwipeRow(this);
            swipe.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            swipe.addView(item,-1,-2);
            swipe.setOnClickListener(v->remove.run());
            recent.addView(swipe);
            space(recent,9);
        }
        space(recent,8);
    }

    private View undoBar;
    private final Runnable commitRemoval=()->finishRemoval(false);

    private void finishRemoval(boolean undo) {
        if(undoBar==null)return;
        root.removeCallbacks(commitRemoval);
        ((ViewGroup)undoBar.getParent()).removeView(undoBar);
        undoBar=null;
        history.finishRemoval(undo);
    }

    private void removeRecent(LinearLayout recent,ReadingHistory.Entry entry) {
        int count=history.stageRemoval(entry);
        recentDocuments(recent);
        if(undoBar!=null) {
            root.removeCallbacks(commitRemoval);
            ((ViewGroup)undoBar.getParent()).removeView(undoBar);
        }
        LinearLayout bar=row();
        undoBar=bar;
        bar.setBackground(shape(INK,16,0));
        bar.setElevation(dp(5));
        bar.setPadding(dp(16),0,dp(4),0);
        bar.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        String status=count==1?"Removed from recents":count+" removed from recents";
        fill(bar,text(status,14,PAPER,false));
        TextView undo=text("Undo",15,night?0xff4932b6:0xffcfc5ff,true);
        undo.setGravity(Gravity.CENTER);
        undo.setPadding(dp(16),0,dp(16),0);
        tap(undo,()->{
            finishRemoval(true);
            recentDocuments(recent);
        });
        bar.addView(undo,-2,dp(48));
        FrameLayout host=findViewById(android.R.id.content);
        FrameLayout.LayoutParams params=new FrameLayout.LayoutParams(-1,-2,Gravity.BOTTOM);
        params.setMargins(root.getPaddingLeft(),0,root.getPaddingRight(),
                root.getPaddingBottom()+bottomBar.getHeight()+dp(8));
        host.addView(bar,params);
        reveal(bar);
        int timeout=5000;
        if(Build.VERSION.SDK_INT>=29) {
            android.view.accessibility.AccessibilityManager manager=getSystemService(android.view.accessibility.AccessibilityManager.class);
            timeout=manager.getRecommendedTimeoutMillis(timeout,
                    android.view.accessibility.AccessibilityManager.FLAG_CONTENT_TEXT |
                    android.view.accessibility.AccessibilityManager.FLAG_CONTENT_CONTROLS);
        }
        root.postDelayed(commitRemoval,timeout);
    }

    private android.animation.ObjectAnimator quickPulse;

    private void cancelQuickPulse() {
        android.animation.ObjectAnimator pulse=quickPulse;
        quickPulse=null;
        if (pulse!=null) pulse.end();
    }

    private void quickOpen(Tool tool,ImageView icon) {
        if (quickPulse!=null) return;
        if (!android.animation.ValueAnimator.areAnimatorsEnabled()) {
            open(tool);
            return;
        }
        quickPulse=android.animation.ObjectAnimator.ofPropertyValuesHolder(icon,
                android.animation.PropertyValuesHolder.ofFloat(View.SCALE_X,1f,.89f,1.035f,1f),
                android.animation.PropertyValuesHolder.ofFloat(View.SCALE_Y,1f,.89f,1.035f,1f));
        quickPulse.setDuration(150);
        quickPulse.setInterpolator(new android.view.animation.LinearInterpolator());
        quickPulse.addListener(new android.animation.AnimatorListenerAdapter() {
            @Override public void onAnimationEnd(android.animation.Animator animation) {
                if (quickPulse!=animation) return;
                quickPulse=null;
                if (icon.isAttachedToWindow() && !running && !isFinishing()) open(tool);
            }
        });
        quickPulse.start();
    }

    // The vector selectors follow the in-app palette independently of system night mode.
    private ImageView toolIcon(Tool tool,int boxDp,int glyphDp) {
        ImageView symbol=new ImageView(this);
        symbol.setImageResource(ICONS[tool.ordinal()]);
        symbol.setScaleType(ImageView.ScaleType.FIT_CENTER);
        symbol.setActivated(night);
        int inset=(dp(boxDp)-dp(glyphDp))/2;
        symbol.setLayoutParams(new LinearLayout.LayoutParams(dp(boxDp),dp(boxDp)));
        symbol.setPadding(inset,inset,inset,inset);
        symbol.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        return symbol;
    }

    private void entry(LinearLayout parent,Tool t,boolean stars) {
        LinearLayout line=row();
        line.setBackground(shape(CARD,18,LINE));
        line.setPadding(dp(11),dp(7),dp(7),dp(7));
        line.addView(toolIcon(t,40,24));
        space(line,12);
        fill(line,text(t.title,15,INK,true));
        if (stars) line.addView(star(t));
        else line.addView(icon(R.drawable.ic_chevron_right,MUTED,18),dp(24),dp(24));
        tap(line,()->open(t));
        parent.addView(line);
        gap(parent);
    }
    private void library() {
        if (tab==2) {
            for (Tool t:Tool.values()) if (favorite(t)) entry(body,t,true);
            if (body.getChildCount()==0) {
                space(body,48);
                LinearLayout empty=column();
                empty.setBackground(shape(CARD,24,LINE));
                empty.setGravity(Gravity.CENTER);
                empty.setPadding(dp(22),dp(32),dp(22),dp(32));
                empty.addView(icon(R.drawable.ic_star,ACCENT,42),dp(42),dp(42));
                space(empty,18);
                empty.addView(text("Your favorite tools",20,INK,true),-2,-2);
                TextView help=label("Tap the star beside a tool to keep it here.",15,MUTED);
                help.setGravity(Gravity.CENTER);
                empty.addView(help);
                space(empty,12);
                empty.addView(button("Explore tools",true,()->section(1,false)));
                body.addView(empty);
            }
            return;
        }
        LinearLayout bar=row();
        bar.setBackground(shape(CARD,18,LINE));
        bar.setPadding(dp(15),0,0,0);
        bar.addView(icon(R.drawable.ic_search,MUTED,21),dp(21),dp(21));
        search=new EditText(this);
        search.setHint("Search 30 tools");
        search.setBackground(null);
        search.setTextColor(INK);
        search.setHintTextColor(MUTED);
        search.setTextSize(16);
        search.setSingleLine();
        search.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
        search.setPadding(dp(10),dp(12),0,dp(12));
        search.setText(query);
        fill(bar,search);
        ImageView clear=control(R.drawable.ic_x,"Clear search",()->search.setText(""));
        clear.setVisibility(query.isEmpty()?View.INVISIBLE:View.VISIBLE);
        bar.addView(clear);
        body.addView(bar);
        gap(body);
        HorizontalScrollView strip=new HorizontalScrollView(this);
        strip.setHorizontalScrollBarEnabled(false);
        LinearLayout chips=row();
        strip.addView(chips);
        body.addView(strip);
        gap(body);
        LinearLayout results=column();
        body.addView(results);
        String[] groups={"All","Organize","Convert","Security","Advanced"};
        Runnable render=()->{
            results.removeAllViews();
            for (int i=0;i<groups.length;i++) {
                TextView chip=(TextView)chips.getChildAt(i);
                chip.setTextColor(i==group?Color.WHITE:MUTED);
                chip.setBackground(shape(i==group?PRIMARY:CARD,18,i==group?0:LINE));
            }
            int last=0;
            for (Tool t:Tool.values()) {
                int n=t.ordinal(), category=n<9?1:n<16?2:n<22?3:4;
                if (group!=0 && category!=group) continue;
                if (!t.title.toLowerCase(Locale.ROOT).contains(query.trim().toLowerCase(Locale.ROOT))) continue;
                if (last!=category && group==0 && query.trim().isEmpty()) {
                    results.addView(label(groups[category],18,INK));
                    last=category;
                }
                entry(results,t,true);
            }
            if (results.getChildCount()==0) results.addView(label("No matches. Try another word or category.",16,MUTED));
        };
        for (int i=0;i<groups.length;i++) {
            int index=i;
            TextView chip=text(groups[i],14,MUTED,true);
            chip.setGravity(Gravity.CENTER);
            chip.setPadding(dp(15),0,dp(15),0);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-2,dp(48));
            lp.setMarginEnd(dp(8));
            chips.addView(chip,lp);
            tap(chip,()->{group=index;render.run();reveal(results);});
            if (group==i) strip.post(()->strip.scrollTo(chip.getLeft(),0));
        }
        search.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void afterTextChanged(Editable s){}
            public void onTextChanged(CharSequence s,int start,int before,int count){
                query=s.toString();
                clear.setVisibility(query.isEmpty()?View.INVISIBLE:View.VISIBLE);
                render.run();
            }
        });
        render.run();
    }


    // Direct opens already have a document or launch the Android picker themselves.
    private void directRead(Uri uri) {
        quickRead=true;
        open(Tool.VIEW);
        if(tool!=Tool.VIEW)return;
        if(uri==null)pick();
        else onActivityResult(1,RESULT_OK,new Intent().setData(uri));
    }

    private void open(Tool choice) {
        finishRemoval(false);
        getSystemService(android.view.inputmethod.InputMethodManager.class).hideSoftInputFromWindow(root.getWindowToken(),0);
        savedScroll=scroll==null?0:scroll.getScrollY();
        tool=choice;
        returnPage=0;
        folder=new File(getCacheDir(),"job-"+UUID.randomUUID());
        if (!folder.mkdir()) { home(); error("Storage unavailable"); return; }
        output=new File(folder,"result."+choice.extension());
        if(!quickRead)buildForm();
    }

    private void field(String spec) {
        String[] pair=spec.split("=",2);
        String[] parts=pair[0].split("\\|",2);
        String name=parts[0].replaceFirst("^[!#+]","");
        String value=pair.length>1?pair[1]:"";
        form.addView(label(name,14,MUTED));
        if (value.contains("/")) {
            Spinner spinner=new Spinner(this);
            spinner.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_spinner_dropdown_item,value.split("/")){
                @Override public View getView(int i,View recycled,ViewGroup parent) {
                    TextView v=text(getItem(i),16,INK,false);
                    v.setGravity(Gravity.CENTER_VERTICAL);
                    v.setCompoundDrawables(null,null,graphic(R.drawable.ic_chevron_down,MUTED,18),null);
                    return v;
                }
            });
            spinner.setBackground(shape(PAPER,15,LINE));
            spinner.setPadding(dp(15),0,dp(15),0);
            form.addView(spinner,-1,dp(50));
            fields.add(()->spinner.getSelectedItem().toString());
        } else {
            EditText edit=new EditText(this);
            edit.setContentDescription(name);
            edit.setSingleLine(!spec.startsWith("+"));
            edit.setSaveEnabled(false);
            if (spec.startsWith("#")) {edit.setInputType(InputType.TYPE_CLASS_NUMBER);numbers.add(edit);}
            if (spec.startsWith("!")) {
                edit.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
                edit.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
            }
            edit.setTextColor(INK);
            edit.setHintTextColor(MUTED);
            edit.setBackground(shape(PAPER,15,LINE));
            edit.setPadding(dp(15),dp(12),dp(15),dp(12));
            edit.setMinHeight(dp(50));
            edit.setTextSize(16);
            edit.setOnFocusChangeListener((v,active)->v.setBackground(shape(PAPER,15,active?ACCENT:LINE)));
            if (name.equals("Pages") || name.equals("Page order") || tool==Tool.SIGN && name.equals("Page")) pageField=edit;
            edit.setText(value);
            if (parts.length>1) edit.setHint(parts[1]);
            form.addView(edit);
            if (name.equals("JPEG quality") || name.equals("Opacity %")) {
                SeekBar slider=new SeekBar(this);
                slider.setMin(1);slider.setMax(100);
                slider.setProgress(Integer.parseInt(value));
                slider.setContentDescription(name);
                slider.setThumbTintList(android.content.res.ColorStateList.valueOf(ACCENT));
                slider.setProgressTintList(android.content.res.ColorStateList.valueOf(ACCENT));
                slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
                    public void onProgressChanged(SeekBar s,int n,boolean user) {
                        if (user) edit.setText(String.valueOf(n));
                    }
                    public void onStartTrackingTouch(SeekBar s) {}
                    public void onStopTrackingTouch(SeekBar s) {}
                });
                edit.addTextChangedListener(new TextWatcher() {
                    public void beforeTextChanged(CharSequence s,int a,int b,int c){}
                    public void afterTextChanged(Editable s){}
                    public void onTextChanged(CharSequence s,int a,int b,int c) {
                        try {slider.setProgress(Integer.parseInt(s.toString()));} catch(NumberFormatException ignored){}
                    }
                });
                form.addView(slider,-1,dp(48));
            }
            if (name.equals("Color hex")) {
                LinearLayout colors=row();
                for (String hex:new String[]{"737373","1A1931","E34453","654BE5","0C8B6C"}) {
                    ImageView swatch=new ImageView(this);
                    swatch.setContentDescription("Use color "+hex);
                    swatch.setImageDrawable(shape(Color.parseColor("#"+hex),24,LINE));
                    swatch.setPadding(dp(7),dp(7),dp(7),dp(7));
                    tap(swatch,()->edit.setText(hex));
                    colors.addView(swatch,dp(48),dp(48));
                }
                form.addView(colors);
            }
            fields.add(()->edit.getText().toString());
        }
    }

    private final ArrayList<EditText> numbers=new ArrayList<>();
    private void positionArtwork() {
        int[] values=new int[4];
        try {
            for (int i=0;i<4;i++) values[i]=Integer.parseInt(numbers.get(i).getText().toString());
        } catch (NumberFormatException e) {error("Enter all four values first.");return;}
        boolean crop=tool==Tool.CROP;
        int p=crop?1:values[0];
        if(p<1) {error("Enter a valid page.");return;}
        File pdf=files.get(0);
        LinearLayout panel=panel(crop?"Crop margins":"Place signature",true);
        Dialog dialog=sheet;
        panel.addView(label(crop?"Drag a corner on page 1. These margins apply to all pages.":
                "Page "+p+" · Tap or drag to place. Pinch or use the slider to resize.",14,MUTED));
        previews.load(dialog,pdf,p-1,1024,(bitmap,n,problem)->{
            if(!dialog.isShowing())return;
            if(bitmap==null) {dialog.dismiss();error(problem);return;}
            Point points=previews.dimensions(pdf,p-1);
            Consumer<Bitmap> place=stamp->{
                if(!dialog.isShowing())return;
                PlacementView canvas=new PlacementView(this,bitmap,points,stamp,values);
                panel.addView(canvas,new LinearLayout.LayoutParams(-1,0,1));
                if(!crop) {
                    LinearLayout size=row();
                    SeekBar slider=new SeekBar(this);
                    slider.setContentDescription("Signature width in points");
                    slider.setMax(canvas.maxWidth());
                    slider.setMin(Math.min(20,canvas.maxWidth()));
                    TextView width=label("",14,MUTED);
                    width.setMinWidth(dp(64));
                    Runnable sync=()->{
                        slider.setProgress(canvas.widthPoints());
                        width.setText(getString(R.string.signature_width,canvas.widthPoints()));
                    };
                    canvas.onResize(sync);
                    sync.run();
                    slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
                        public void onProgressChanged(SeekBar s,int n,boolean user) {
                            if(user)canvas.resize(n);
                        }
                        public void onStartTrackingTouch(SeekBar s) {}
                        public void onStopTrackingTouch(SeekBar s) {}
                    });
                    fill(size,slider);
                    size.addView(width);
                    panel.addView(size);
                }
                panel.addView(button(crop?"Apply margins":"Use position",true,()->{
                    int[] result=canvas.values(p);
                    for(int i=0;i<4;i++) numbers.get(i).setText(String.valueOf(result[i]));
                    dialog.dismiss();
                }));
            };
            if(crop)place.accept(null);
            else previews.load(dialog,files.get(1),0,400,(signature,num,issue)->{
                if(!dialog.isShowing())return;
                if(signature==null) {dialog.dismiss();error(issue);}
                else place.accept(signature);
            });
        });
    }

    private void buildForm() {
        numbers.clear();
        layout(tool.title);
        LinearLayout intro=row();
        intro.setPadding(dp(14),dp(12),dp(14),dp(12));
        intro.setBackground(shape(CARD,20,LINE));
        intro.addView(toolIcon(tool,42,28));
        space(intro,8);
        fill(intro,label(tool.description,15,MUTED));
        body.addView(intro);
        space(body,18);
        body.addView(text(tool.multiple()?"Files in order":tool.minFiles()>1?"Source files":"Document",17,INK,true));
        space(body,10);
        list=column();
        body.addView(list);
        add=button("Choose file",false,this::pick);
        add.setBackground(shape(SOFT,18,0));
        add.setMinHeight(dp(72));
        add.setCompoundDrawables(graphic(R.drawable.ic_plus,ACCENT,21),null,graphic(R.drawable.ic_folder_open,ACCENT,22),null);
        body.addView(add);
        if (tool.fields.length>0) {
            space(body,20);
            body.addView(text("Options",17,INK,true));
            gap(body);
            form=column();
            form.setPadding(dp(12),dp(6),dp(12),dp(14));
            form.setBackground(shape(CARD,20,LINE));
            body.addView(form);
            for (String spec : tool.fields) field(spec);
        }
        space(body,16);
        gap(root);
        String verb=switch(tool) {
            case VIEW -> "Read PDF";
            case REDACT -> "Mark private areas";
            case SPLIT -> "Split & save ZIP";
            case RENDER, EMBEDDED -> "Export images";
            case TEXT -> "Export text";
            case COMPARE -> "Save comparison";
            case NUMBERS -> "Number pages";
            case CLEAN -> "Remove metadata";
            case ORGANIZE -> "Save page order";
            case METADATA, BOOKMARKS, ROTATE, SORT, REMOVE, EXTRACT, RESIZE, SHEET -> "Save PDF copy";
            case IMAGES -> "Create PDF";
            default -> tool.title;
        };
        action=button(verb,true,this::start);
        action.setCompoundDrawables(null,null,graphic(R.drawable.ic_arrow_right,Color.WHITE,20),null);
        root.addView(action);
        refreshFiles();
    }

    private void refreshFiles() {refreshFiles(true);}
    private void refreshFiles(boolean thumbnails) {
        list.removeAllViews();
        File first=files.isEmpty()?null:files.get(0);
        if(firstInput!=null && !Objects.equals(firstInput,first) && pageField!=null) pageField.setText("");
        firstInput=first;
        if(tool.multiple() && files.size()>1) list.addView(label("Hold and drag files to change the order",13,MUTED));
        for(int i=0;i<files.size();i++) {
            int index=i;
            File file=files.get(i);
            LinearLayout line=row();
            line.setPadding(dp(8),dp(8),dp(4),dp(8));
            line.setBackground(shape(CARD,16,LINE));
            if(tool.multiple() && files.size()>1) {
                ImageView grip=icon(R.drawable.ic_grip_vertical,MUTED,16);
                line.addView(grip,dp(16),dp(24));
                space(line,4);
                line.setOnLongClickListener(v->v.startDragAndDrop(ClipData.newPlainText("RustPDF","file"),
                        new View.DragShadowBuilder(v),file,0));
                line.setOnDragListener((v,e)->{
                    if (!(e.getLocalState() instanceof File)) return false;
                    switch (e.getAction()){
                        case DragEvent.ACTION_DRAG_ENTERED: v.setBackground(shape(SOFT,16,ACCENT));break;
                        case DragEvent.ACTION_DRAG_LOCATION:
                            int[] loc=new int[2];v.getLocationInWindow(loc);
                            int[] parent=new int[2];scroll.getLocationInWindow(parent);
                            float y=loc[1]+e.getY()-parent[1];
                            if (y<dp(60)) scroll.scrollBy(0,-dp(12));
                            if (y>scroll.getHeight()-dp(60)) scroll.scrollBy(0,dp(12));
                            break;
                        case DragEvent.ACTION_DROP:
                            int from=files.indexOf(e.getLocalState());
                            if(from>=0 && from!=index) {
                                files.add(index,files.remove(from));names.add(index,names.remove(from));
                                refreshFiles();reveal(list);
                            }
                            break;
                        case DragEvent.ACTION_DRAG_EXITED:
                        case DragEvent.ACTION_DRAG_ENDED: v.setBackground(shape(CARD,16,LINE));break;
                    }
                    return true;
                });
            }
            ImageView thumb=icon(tool.image(i)?R.drawable.ic_images:R.drawable.ic_file_text,ACCENT,24);
            thumb.setBackground(shape(SOFT,9,0));
            thumb.setPadding(dp(4),dp(4),dp(4),dp(4));
            line.addView(thumb,dp(48),dp(64));
            space(line,10);
            LinearLayout info=column();
            TextView title=text(names.get(i),14,INK,true);
            title.setMaxLines(2);
            title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
            info.addView(title);
            space(info,5);
            String size=android.text.format.Formatter.formatShortFileSize(this,file.length());
            TextView detail=text(size,12,MUTED,false);
            info.addView(detail);
            fill(line,info);
            boolean image=tool.image(i);
            if (thumbnails) previews.load(thumb,file,0,220,(b,total,problem)->{
                if (b!=null) {
                    thumb.setImageBitmap(b);
                    detail.setText(image?size+"  ·  Preview":total+(total==1?" page  ·  ":" pages  ·  ")+size);
                } else detail.setText(getString(R.string.no_preview,size));
            });
            tap(line,()->filePreview(file,image));
            if (i>0 && tool.multiple()) {
                line.addView(control(R.drawable.ic_move_up,"Move up",()->{
                    Collections.swap(files,index,index-1);
                    Collections.swap(names,index,index-1);
                    refreshFiles();
                }));
            }
            line.addView(control(R.drawable.ic_x,"Remove input",()->{
                if(index==0 && files.size()==2 && tool.image(1) && !tool.multiple()) {
                    files.remove(1).delete();
                    names.remove(1);
                }
                File removed=files.remove(index);
                if(!removed.equals(original)) removed.delete();
                names.remove(index);
                refreshFiles();
            }));
            list.addView(line);
            gap(list);
        }
        if (first!=null && !tool.image(0) && tool!=Tool.VIEW) {
            LinearLayout row=row();
            fill(row,button("Preview",false,()->filePreview(first,false)));
            if(pageField!=null && tool!=Tool.SIGN) {
                space(row,6);
                fill(row,button(tool==Tool.ORGANIZE?"Organize":"Select pages",false,()->pagePicker(tool==Tool.ORGANIZE)));
            }
            list.addView(row);
            gap(list);
        }
        if (first!=null && (tool==Tool.CROP || tool==Tool.SIGN && files.size()==2)) {
            list.addView(button(tool==Tool.CROP?"Drag crop corners":"Place signature",false,this::positionArtwork));
            gap(list);
        }
        add.setVisibility(files.size()>=tool.maxFiles()?View.GONE:View.VISIBLE);
        add.setText(tool.image(files.size())?(tool==Tool.SIGN?"Add signature image":tool==Tool.WATERMARK?"Add image instead":"Choose images"):
                files.isEmpty()?(tool==Tool.MERGE?"Choose PDFs":"Choose PDF"):tool==Tool.OVERLAY?"Choose overlay PDF":"Add PDF");
        action.setEnabled(files.size()>=tool.minFiles());
        action.setAlpha(action.isEnabled()?1:.45f);
    }

    private void filePreview(File file,boolean image) {
        LinearLayout panel=panel("Preview",true);
        Dialog dialog=sheet;
        TextView status=label("Loading…",14,MUTED);
        panel.addView(status);
        if (image) {
            ImageView view=new ImageView(this);
            panel.addView(view,new LinearLayout.LayoutParams(-1,0,1));
            previews.load(view,file,0,900,(bitmap,n,problem)->{
                if(!dialog.isShowing())return;
                view.setImageBitmap(bitmap);
                status.setText(problem==null?"Image preview":problem);
            });
        } else {
            previews.load(dialog,file,0,220,(bitmap,n,problem)->{
                if(!dialog.isShowing())return;
                if(bitmap==null){status.setText(problem);return;}
                PageView view=new PageView(this,previews,file,n,bitmap,
                        p->status.setText(getString(R.string.preview_count,p+1,n)));
                panel.addView(view,new LinearLayout.LayoutParams(-1,0,1));
                status.setText(getString(R.string.preview_count,1,n));
                if (tool==Tool.SIGN && file.equals(files.get(0))) {
                    gap(panel);
                    panel.addView(button("Sign this page",true,()->{
                        pageField.setText(String.valueOf(view.page()+1));dialog.dismiss();
                    }));
                }
            });
        }
    }

    private void pick() {
        boolean image=tool.image(files.size());
        Intent intent=new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(image?"image/*":"application/pdf").putExtra(Intent.EXTRA_ALLOW_MULTIPLE,tool.multiple());
        if (image) intent.putExtra(Intent.EXTRA_MIME_TYPES,new String[]{"image/png","image/jpeg","image/webp"});
        startActivityForResult(intent,1);
    }

    private String name(Uri uri) {
        try (Cursor c=getContentResolver().query(uri,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)) {
            if (c!=null && c.moveToFirst()) return c.getString(0);
        }
        catch (RuntimeException ignored) {}
        return "Document";
    }

    @Override protected void onActivityResult(int request,int result,Intent data) {
        super.onActivityResult(request,result,data);
        if(request==3) {
            if(result==RESULT_OK && data!=null && data.getData()!=null) {
                Intent view=new Intent(Intent.ACTION_VIEW).setDataAndType(data.getData(),"application/pdf")
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                try {startActivity(view);} catch (ActivityNotFoundException e){error("No PDF viewer available.");}
            }
            return;
        }
        if (request==4) {
            if (result==RESULT_OK && data!=null && data.getData()!=null && readerTools!=null)
                readerTools.write(data.getData());
            return;
        }
        if (result!=RESULT_OK || data==null || tool==null) {
            exporting=false;
            if (quickRead) home();
            return;
        }
        if (request==1) {
            ArrayList<Uri> uris=new ArrayList<>();
            if (data.getClipData()!=null) {
                ClipData clip=data.getClipData();
                for (int i=0;i<clip.getItemCount();i++) uris.add(clip.getItemAt(i).getUri());
            } else if (data.getData()!=null) uris.add(data.getData());
            if (uris.size()+files.size()>tool.maxFiles()) { error("Too many files"); return; }
            File dir=folder;
            boolean image=tool.image(files.size());
            boolean reopening=uris.size()==1 && history.entries.stream().anyMatch(e->e.uri.equals(uris.get(0)));
            background(()->{
                ArrayList<File> copies=new ArrayList<>();
                ArrayList<String> labels=new ArrayList<>();
                try {
                    Engine.importBatch(dir, batch -> {
                        for (Uri uri:uris) {
                            String mime=getContentResolver().getType(uri);
                            String ext=!image?".pdf":"image/png".equals(mime)?".png":"image/webp".equals(mime)?".webp":".jpg";
                            File f=File.createTempFile("source",ext,batch);
                            try (InputStream in=getContentResolver().openInputStream(uri);OutputStream out=new FileOutputStream(f)) {
                                if (in==null) throw new IOException("Cannot read this document. Try selecting it again.");
                                Engine.copy(in,out);
                            }
                            if (image) {
                                BitmapFactory.Options opts=new BitmapFactory.Options();
                                opts.inJustDecodeBounds=true;
                                BitmapFactory.decodeFile(f.getPath(),opts);
                                if (opts.outWidth<=0 || opts.outHeight<=0 || (long)opts.outWidth*opts.outHeight>24000000)
                                    throw new IOException("Choose a supported image up to 24 megapixels");
                            }
                            copies.add(f);
                            labels.add(Objects.toString(name(uri),"Document"));
                        }
                    });
                } catch(FileNotFoundException | SecurityException denied) {
                    if(!reopening)throw denied;
                    return ()->{
                        home();
                        new AlertDialog.Builder(this).setTitle("PDF unavailable")
                                .setMessage("The file may have moved or access has changed. Select it again to continue.")
                                .setNegativeButton("Close",null).setPositiveButton("Choose PDF",(d,i)->{
                                    directRead(null);
                                }).show();
                    };
                }
                return ()->{
                    if(tool==Tool.VIEW && files.isEmpty() && uris.size()==1)readerUri=uris.get(0);
                    files.addAll(copies);
                    names.addAll(labels);
                    if (quickRead && !files.isEmpty()) {quickRead=false;start();}
                    else {
                        refreshFiles();reveal(list);
                        if(tool==Tool.SIGN && files.size()==2)positionArtwork();
                    }
                };
            });
        } else if (request==2 && data.getData()!=null) {
            File copy=exporting?files.get(0):output;
            exporting=false;
            background(()->{
                try (OutputStream out=getContentResolver().openOutputStream(data.getData(),"wt")) {
                    if (out==null) throw new IOException("Cannot write to this destination");
                    java.nio.file.Files.copy(copy.toPath(),out);
                }
                return this::savedCopy;
            });
        }
    }

    private View success;
    private void savedCopy() {
        StarReminder.recordUse(preferences);
        FrameLayout host=findViewById(android.R.id.content);
        if(success!=null)host.removeView(success);
        LinearLayout message=row();
        success=message;
        message.setBackground(shape(0xff14664f,24,0));
        message.setElevation(dp(5));
        message.setPadding(dp(16),dp(12),dp(20),dp(12));
        TextView tick=text("\u2713",18,Color.WHITE,true);
        message.addView(tick);
        space(message,9);
        message.addView(text("Saved a copy",15,Color.WHITE,true));
        FrameLayout.LayoutParams params=new FrameLayout.LayoutParams(-2,-2,Gravity.CENTER_HORIZONTAL|Gravity.BOTTOM);
        params.bottomMargin=root.getPaddingBottom()+dp(28);
        host.addView(message,params);
        message.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        message.announceForAccessibility("Saved a copy");
        if(android.animation.ValueAnimator.areAnimatorsEnabled()) {
            message.setTranslationY(dp(12));
            message.setAlpha(0);
            message.animate().translationY(0).alpha(1).setDuration(180).start();
            tick.setScaleX(.4f);
            tick.setScaleY(.4f);
            tick.animate().scaleX(1).scaleY(1).setInterpolator(new android.view.animation.OvershootInterpolator(1.4f))
                    .setDuration(260).start();
        }
        message.postDelayed(()->message.animate().alpha(0).setDuration(160).withEndAction(()->{
            host.removeView(message);
            if(success==message)success=null;
        }).start(),2200);
    }

    private Previews previews;
    private File original;
    private String originalName;
    private int returnPage;
    private boolean exporting,external;
    private LinearLayout form;
    private EditText pageField;
    private File firstInput;
    private Dialog sheet;
    private boolean marking;

    private void start() {
        if (tool==Tool.VIEW || tool==Tool.REDACT) {
            read(files.get(0),returnPage);
            return;
        }
        String[] args=fields.stream().map(Supplier::get).toArray(String[]::new);
        if (tool==Tool.ORGANIZE && args[0].isEmpty()) {pagePicker(true);return;}
        submit(tool,args,output,n->save());
    }

    private void save() {
        String type=switch(tool.extension()) { case "txt" -> "text/plain"; case "zip" -> "application/zip"; default -> "application/pdf"; };
        startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(type).putExtra(Intent.EXTRA_TITLE,"RustPDF-"+tool.id()+"."+tool.extension()),2);
    }

    private AlertDialog loading;
    private void cancelPreview() {
        if (loading==null) return;
        loading.dismiss();
        loading=null;
        previews.clear();
        busy(false);
        if(list!=null)refreshFiles(false);
        else if(external)finish();
        else home();
    }

    private void read(File file,int initial) {
        busy(true);
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle("Opening PDF")
                .setMessage(names.get(files.indexOf(file)))
                .setNegativeButton("Cancel",(d,i)->cancelPreview())
                .setOnCancelListener(d->cancelPreview()).create();
        loading=dialog;
        root.postDelayed(()->{
            if (loading==dialog && !isFinishing() && !isDestroyed()) dialog.show();
        },800);
        int available=root.getWidth()>0?root.getWidth():getResources().getDisplayMetrics().widthPixels;
        int fitWidth=Math.min(previews.maxWidth,Math.max(1,available-2*dp(3)));
        previews.load(this,file,0,fitWidth,(bitmap,total,error)->{
            if (loading!=dialog) return;
            dialog.dismiss();
            loading=null;
            busy(false);
            if (bitmap==null) {
                if(list==null)buildForm();
                refreshFiles(false);
                AlertDialog.Builder failure=new AlertDialog.Builder(this).setTitle("Cannot preview PDF")
                        .setMessage(error).setNegativeButton("Close",null);
                if (Previews.PROTECTED.equals(error))
                    failure.setPositiveButton("Unlock PDF",(d,i)->use(Tool.UNLOCK,file));
                else failure.setPositiveButton("Retry",(d,i)->read(file,initial));
                failure.show();
                return;
            }
            if(tool==Tool.VIEW && readerUri!=null && !file.equals(countedFile)) {
                countedFile=file;
                StarReminder.recordUse(preferences);
            }
            if(tool==Tool.VIEW)reading=history.remember(readerUri,names.get(files.indexOf(file)),total,bitmap);
            viewer(file,bitmap,total,reading!=null?reading.page:Math.max(0,Math.min(total-1,initial)));
        });
    }

    private LinearLayout readerBar;
    private boolean immersive;

    private void setReading(boolean hide) {
        immersive=hide;
        if (readerTools!=null) readerTools.dock.setVisibility(hide?View.GONE:View.VISIBLE);
        WindowInsetsControllerCompat bars=WindowCompat.getInsetsController(getWindow(),root);
        bars.setSystemBarsBehavior(WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        if (hide) bars.hide(WindowInsetsCompat.Type.systemBars());
        else bars.show(WindowInsetsCompat.Type.systemBars());
        if(scrubber!=null)scrubber.setVisibility(hide?View.GONE:View.VISIBLE);
        if (readerBar!=null) {
            readerBar.setVisibility(hide?View.GONE:View.VISIBLE);
            if (!hide) reveal(readerBar);
        }
        root.requestApplyInsets();
    }

    private void exitReading() {
        if (readerTools!=null) readerTools.close();
        if(readerBar!=null)root.setBackgroundColor(PAPER);
        readerBar=null;
        if (immersive) setReading(false);
    }

    private ReaderTools readerTools;

    private final class ReaderTools implements PageView.Overlay {
        final File file;
        final int total;
        final PageView view;
        final LinearLayout dock=column();
        final ArrayList<ReaderPdf.Edit> edits=new ArrayList<>();
        final ArrayDeque<Runnable> undoStack=new ArrayDeque<>();
        final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        final ArrayList<List<RectF>> matches=new ArrayList<>();
        int hitPage=-1,hitIndex;
        float ratio;
        String query="";
        String mode="";
        TextView status;
        ImageView undo;
        Button save,matchAction;
        volatile int generation;

        ReaderTools(File file,int total) {
            this.file=file;
            this.total=total;
            view=preview;
            view.overlay=this;
            undo=control(R.drawable.ic_undo_2,"Undo last edit",()->{
                generation++;
                if (!undoStack.isEmpty()) undoStack.pop().run();
                update();
            });
            readerBar.addView(undo,readerBar.getChildCount()-2);
            dock.setBackgroundColor(CARD);
            dock.setElevation(dp(5));
            root.addView(dock);
            toolbar();
        }

        boolean dirty() {return !edits.isEmpty();}
        void close() {
            generation++;
            view.overlay=null;
            view.marker(0);
            view.selecting=false;
            readerTools=null;
        }

        private void item(LinearLayout bar,int icon,String name,Runnable action) {
            LinearLayout actionCell=column();
            actionCell.setGravity(Gravity.CENTER);
            actionCell.setMinimumHeight(dp(60));
            actionCell.setPadding(dp(2),dp(8),dp(2),dp(8));
            actionCell.setContentDescription(name);
            actionCell.addView(icon(icon,ACCENT,22),dp(22),dp(22));
            space(actionCell,5);
            TextView label=text(name,12,INK,false);
            label.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
            label.setGravity(Gravity.CENTER);
            label.setSingleLine();
            label.setEllipsize(TextUtils.TruncateAt.END);
            actionCell.addView(label,-1,-2);
            tap(actionCell,action);
            bar.addView(actionCell,new LinearLayout.LayoutParams(0,-1,1));
        }

        void toolbar() {
            generation++;
            view.marker(0);
            view.selecting=false;
            matchAction=null;
            mode="";
            matches.clear();
            view.redraw();
            getSystemService(android.view.inputmethod.InputMethodManager.class)
                    .hideSoftInputFromWindow(view.getWindowToken(),0);
            dock.removeAllViews();
            LinearLayout bar=row();
            bar.setPadding(dp(4),0,dp(4),0);
            item(bar,R.drawable.ic_layout_grid,"Pages",()->grid(file,total,0));
            item(bar,R.drawable.ic_highlight,"Highlight",()->mode("Highlight"));
            item(bar,R.drawable.ic_file_pen_line,"Edit text",()->mode("Edit text"));
            item(bar,R.drawable.ic_grid_2x2,"Tools",()->leave(()->actions(file)));
            dock.addView(bar);
            save=null;
            update();
        }

        void editActions() {
            LinearLayout line=row();
            line.setPadding(dp(12),dp(4),dp(12),dp(6));
            save=button("Save a copy",true,this::saveCopy);
            fill(line,save);
            dock.addView(line);
            update();
        }

        void update() {
            undo.setVisibility(dirty()?View.VISIBLE:View.GONE);
            if (save!=null) {
                save.setEnabled(dirty());
                save.setAlpha(dirty()?1:.45f);
            }
            view.redraw();
        }

        void leave(Runnable next) {
            if (!dirty()) {next.run();return;}
            new AlertDialog.Builder(MainActivity.this).setTitle("Discard unsaved edits?")
                    .setMessage("Save a copy to keep your changes.")
                    .setPositiveButton("Discard",(d,i)->{edits.clear();undoStack.clear();toolbar();next.run();})
                    .setNegativeButton("Stay",null).show();
        }

        void saveCopy() {
            if (!dirty()) return;
            generation++;
            startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).setType("application/pdf")
                    .addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_TITLE,"RustPDF-edited.pdf"),4);
        }

        void write(Uri uri) {
            if (uri.equals(readerUri)) {error("Choose a new file for the edited copy.");return;}
            List<ReaderPdf.Edit> snapshot=new ArrayList<>(edits);
            File result=new File(folder,"edited.pdf");
            background(()->{
                try {
                    ReaderPdf.save(file,result,snapshot);
                    try (OutputStream stream=getContentResolver().openOutputStream(uri,"wt")) {
                        if (stream==null) throw new IOException("Cannot write to this destination");
                        java.nio.file.Files.copy(result.toPath(),stream);
                    }
                } finally {result.delete();}
                return ()->{
                    if (readerTools!=this) return;
                    edits.clear();
                    undoStack.clear();
                    toolbar();
                    savedCopy();
                    new AlertDialog.Builder(MainActivity.this).setTitle("Edited copy saved")
                            .setMessage("Continue with the edited document or return to the original?")
                            .setPositiveButton("Open copy",(d,i)->{
                                releaseJob();
                                exitReading();
                                root.removeAllViews();
                                progress=new ProgressBar(MainActivity.this,null,android.R.attr.progressBarStyleHorizontal);
                                root.addView(progress,-1,dp(3));
                                directRead(uri);
                            }).setNegativeButton("Original",null).show();
                };
            });
        }

        void penBar() {
            LinearLayout bar=row();
            bar.setPadding(dp(8),dp(4),dp(8),dp(4));
            ImageView pen=control(R.drawable.ic_highlight,"Yellow highlighter",()->{});
            ImageView hand=control(R.drawable.ic_arrow_down_up,"Scroll page",()->{});
            Consumer<Boolean> choosePen=active->{
                view.marker(active?0x61ffd600:0);
                pen.setSelected(active);
                hand.setSelected(!active);
                pen.setBackground(active?shape(0xffffdf52,16,0):null);
                pen.setImageTintList(android.content.res.ColorStateList.valueOf(active?0xff322900:INK));
                hand.setBackground(active?null:shape(SOFT,16,0));
            };
            pen.setOnClickListener(v->choosePen.accept(true));
            hand.setOnClickListener(v->choosePen.accept(false));
            bar.addView(pen);
            bar.addView(hand);
            space(bar,8);
            save=button("Save a copy",true,this::saveCopy);
            save.setTextSize(14);
            save.setPadding(dp(6),0,dp(6),0);
            fill(bar,save);
            bar.addView(control(R.drawable.ic_x,"Done",this::toolbar));
            dock.addView(bar);
            choosePen.accept(true);
            update();
        }

        void mode(String name) {
            toolbar();
            mode=name;
            dock.removeAllViews();
            if (name.equals("Highlight")) {penBar();return;}
            LinearLayout line=row();
            status=text("",13,INK,true);
            status.setPadding(dp(14),0,0,0);
            fill(line,status);
            ImageView scrollMode=control(R.drawable.ic_arrow_down_up,"Scroll page",()->{});
            if (!name.equals("Find")) {
                scrollMode.setOnClickListener(v->{
                    generation++;
                    view.selecting=!view.selecting;
                    scrollMode.setBackground(view.selecting?null:shape(SOFT,16,0));
                    status.setText(view.selecting?"Select an editing tool below":"Scroll to move • Tap a tool to resume");
                });
                line.addView(scrollMode);
            }
            line.addView(control(R.drawable.ic_x,"Done",this::toolbar));
            dock.addView(line);
            if (name.equals("Find")) {findBar();return;}
            Button first=button("Add text",true,()->{});
            Button second=button("Replace",false,()->{});
            String primary="Tap a page or drag a text box";
            String secondary="Tap the text you want to replace";
            status.setText(primary);
            first.setOnClickListener(v->{generation++;mode=name;view.selecting=true;scrollMode.setBackground(null);status.setText(primary);choose(first,second);});
            second.setOnClickListener(v->{generation++;mode="Replace";view.selecting=true;scrollMode.setBackground(null);status.setText(secondary);choose(second,first);});
            LinearLayout choices=row();
            choices.setPadding(dp(12),0,dp(12),0);
            fill(choices,first);
            space(choices,8);
            fill(choices,second);
            dock.addView(choices);
            view.selecting=true;
            view.stopScroll();
            editActions();
        }

        void choose(Button active,Button other) {
            active.setBackground(shape(PRIMARY,16,0));
            active.setTextColor(Color.WHITE);
            other.setBackground(shape(PAPER,16,LINE));
            other.setTextColor(ACCENT);
        }

        void findBar() {
            LinearLayout line=row();
            EditText field=new EditText(MainActivity.this);
            field.setHint("Find in PDF");
            field.setFilters(new InputFilter[]{new InputFilter.LengthFilter(256)});
            field.setSingleLine();
            field.setTextSize(16);
            field.setTextColor(INK);
            field.setHintTextColor(MUTED);
            field.setBackground(shape(PAPER,14,LINE));
            field.setPadding(dp(12),dp(10),dp(8),dp(10));
            field.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH);
            field.setText(query);
            field.selectAll();
            status.setText("Enter text to search from this page");
            line.setPadding(dp(10),0,0,dp(6));
            fill(line,field);
            Runnable submit=()->{
                getSystemService(android.view.inputmethod.InputMethodManager.class)
                        .hideSoftInputFromWindow(field.getWindowToken(),0);
                String value=field.getText().toString().trim();
                if (value.isEmpty()) {status.setText("Enter text to search");return;}
                query=value;
                search(view.page(),1);
            };
            field.setOnEditorActionListener((v,id,e)->{submit.run();return true;});
            field.addTextChangedListener(new TextWatcher(){
                public void beforeTextChanged(CharSequence s,int a,int b,int c){}
                public void afterTextChanged(Editable s){}
                public void onTextChanged(CharSequence s,int a,int b,int c) {
                    generation++;
                    matches.clear();
                    view.redraw();
                    matchAction.setVisibility(View.GONE);
                    status.setText("Tap Search to find matches");
                }
            });
            line.addView(control(R.drawable.ic_search,"Search",submit));
            line.addView(control(R.drawable.ic_arrow_left,"Previous match",()->step(-1)));
            line.addView(control(R.drawable.ic_arrow_right,"Next match",()->step(1)));
            dock.addView(line);
            Button apply=button("Highlight match",false,()->{
                if (!matches.isEmpty()) add(new ReaderPdf.Edit(hitPage,matches.get(hitIndex),null,null,0));
            });
            apply.setVisibility(View.GONE);
            matchAction=apply;
            dock.addView(apply);
            field.requestFocus();
            field.post(()->getSystemService(android.view.inputmethod.InputMethodManager.class)
                    .showSoftInput(field,android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT));
        }

        void step(int direction) {
            if (matches.isEmpty()) {status.setText("Run a search first");return;}
            int next=hitIndex+direction;
            if (next>=0 && next<matches.size()) {hitIndex=next;showHit();}
            else search((hitPage+direction+total)%total,direction);
        }

        void showHit() {
            status.setText("Page "+(hitPage+1)+"   •   "+(hitIndex+1)+" of "+matches.size()+" on page");
            matchAction.setVisibility(View.VISIBLE);
            view.focusResult(hitPage,matches.get(hitIndex).get(0),ratio);
        }

        void search(int start,int direction) {
            String needle=query;
            List<ReaderPdf.Edit> snapshot=new ArrayList<>(edits);
            int task=++generation;
            matches.clear();
            view.redraw();
            matchAction.setVisibility(View.GONE);
            status.setText("Searching…");
            io.execute(()->{
                try (var doc=ReaderPdf.open(file)) {
                    boolean hasText=false;
                    for (int i=0;i<total && task==generation;i++) {
                        int p=Math.floorMod(start+i*direction,total);
                        ReaderPdf.Layer layer=new ReaderPdf.Layer(doc,doc.getPage(p));
                        layer.includeEdits(p,snapshot);
                        String text=layer.text.toString().replace('\n',' ');
                        hasText|=!text.trim().isEmpty();
                        ArrayList<List<RectF>> found=new ArrayList<>();
                        for (int j=0;j<=text.length()-needle.length();j++) {
                            if ((j&1023)==0 && generation!=task) return;
                            if (!text.regionMatches(true,j,needle,0,needle.length())) continue;
                            List<RectF> areas=layer.range(j,j+needle.length());
                            if (!areas.isEmpty()) found.add(areas);
                            j+=needle.length()-1;
                        }
                        if (!found.isEmpty()) {
                            float aspect=layer.height/layer.width;
                            runOnUiThread(()->{
                                if (generation!=task) return;
                                matches.addAll(found);
                                hitPage=p;
                                ratio=aspect;
                                hitIndex=direction>0?0:matches.size()-1;
                                showHit();
                            });
                            return;
                        }
                    }
                    message(task,hasText?"No matches":"No searchable text in this PDF");
                } catch (Exception | OutOfMemoryError e) {message(task,"Couldn’t search this PDF");}
            });
        }

        void message(int task,String value) {
            runOnUiThread(()->{
                if (generation==task) status.setText(value);
            });
        }

        void add(ReaderPdf.Edit edit) {
            undoStack.push(()->edits.remove(edit));
            edits.add(edit);
            if (mode.equals("Find")) toolbar();
            else update();
        }

        @Override public void highlight(int p,ReaderPdf.Stroke stroke) {
            add(new ReaderPdf.Edit(p,stroke));
        }

        @Override public void select(int p,RectF area) {
            RectF box=new RectF(area);
            generation++;
            if (mode.equals("Edit text") || mode.equals("Replace")) {
                for (int i=edits.size()-1;i>=0;i--) {
                    ReaderPdf.Edit existing=edits.get(i);
                    if (existing.page==p && existing.value!=null &&
                            existing.areas.get(0).contains(box.centerX(),box.centerY())) {
                        editDialog(p,existing.areas.get(0),existing.source,existing);
                        return;
                    }
                }
            }
            if (mode.equals("Edit text")) {
                if (box.width()<.02f || box.height()<.005f) {
                    box.left=Math.min(.8f,box.left);
                    box.top=Math.min(.95f,box.top);
                    box.right=Math.min(1,box.left+.4f);
                    box.bottom=box.top+.035f;
                }
                editDialog(p,box,null,null);
                return;
            }
            int task=generation;
            status.setText("Reading text…");
            io.execute(()->{
                try (var doc=ReaderPdf.open(file)) {
                    if (generation!=task) return;
                    var layer=new ReaderPdf.Layer(doc,doc.getPage(p));
                    runOnUiThread(()->{
                        if (generation!=task) return;
                        status.setText("Tap text to replace");
                        for (ReaderPdf.Run run:layer.runs) {
                            if (!run.bounds.contains(box.centerX(),box.centerY())) continue;
                            if (!run.editable) break;
                            for (ReaderPdf.Edit e:edits) if (e.page==p && e.source!=null &&
                                    e.source.operator==run.operator) {
                                status.setText("Undo the previous replacement first");
                                return;
                            }
                            editDialog(p,new RectF(run.bounds),run,null);
                            return;
                        }
                        status.setText("No editable text here");
                    });
                } catch (Exception | OutOfMemoryError e) {message(task,"Couldn’t read text on this page");}
            });
        }

        void editDialog(int p,RectF box,ReaderPdf.Run run,ReaderPdf.Edit previous) {
            EditText input=new EditText(MainActivity.this);
            input.setSingleLine();
            input.setHint("Enter text");
            input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(500)});
            input.setTextColor(INK);
            input.setHintTextColor(MUTED);
            input.setBackground(shape(PAPER,12,LINE));
            input.setPadding(dp(16),dp(12),dp(16),dp(12));
            if (previous!=null) {
                input.setText(previous.value);
                input.selectAll();
            } else if (run!=null) {
                if (run.text.length()>500) {status.setText("This text block is too long to replace");return;}
                input.setText(run.text);
                input.selectAll();
            }
            AlertDialog dialog=new AlertDialog.Builder(MainActivity.this)
                    .setTitle(run==null?"Add text":"Replace text").setView(input)
                    .setPositiveButton("Apply",null).setNegativeButton("Cancel",null).show();
            dialog.getButton(DialogInterface.BUTTON_POSITIVE).setOnClickListener(v->{
                String value=input.getText().toString();
                if (value.trim().isEmpty()) {input.setError("Enter text");return;}
                try {
                    float units=com.tom_roush.pdfbox.pdmodel.font.PDType1Font.HELVETICA.getStringWidth(value)/1000;
                    float aspect=view.pageRatio(p);
                    float natural=units*box.height()*aspect*.8f;
                    float scale=Math.min(1,box.width()/natural);
                    if (!Float.isFinite(scale) || units<=0 || scale<.45f) {input.setError("Shorten the text to fit");return;}
                    ReaderPdf.Edit edit=new ReaderPdf.Edit(p,Collections.singletonList(box),value,run,scale);
                    if (previous==null) add(edit);
                    else {
                        int index=edits.indexOf(previous);
                        undoStack.push(()->edits.set(index,previous));
                        edits.set(index,edit);
                        update();
                    }
                    dialog.dismiss();
                } catch (Exception e) {input.setError("Use characters supported by Helvetica");}
            });
        }

        final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
        @Override public void draw(Canvas c,int p,RectF bounds) {
            c.save();
            c.clipRect(bounds);
            c.translate(bounds.left,bounds.top);
            float w=bounds.width(),h=bounds.height();
            for (ReaderPdf.Edit edit:edits) if (edit.page==p) {
                if (edit.stroke!=null) edit.stroke.paint(c,w,h);
                for (RectF b:edit.areas) {
                    if (edit.value==null) {
                        paint.setColor(0x61ffd600);
                        c.drawRect(b.left*w,b.top*h,b.right*w,b.bottom*h,paint);
                    } else {
                        if (edit.source!=null) {
                            paint.setColor(Color.WHITE);
                            c.drawRect(b.left*w,b.top*h,b.right*w,b.bottom*h,paint);
                        }
                        ink.setTextSize(b.height()*h*.8f);
                        ink.setTextScaleX(edit.ratio);
                        c.drawText(edit.value,b.left*w,(b.top+b.height()*.8f)*h,ink);
                    }
                }
            }
            if (p==hitPage) for (int i=0;i<matches.size();i++) {
                paint.setColor(i==hitIndex?0xaaee9226:0x66ffdf42);
                for (RectF b:matches.get(i)) c.drawRect(b.left*w,b.top*h,b.right*w,b.bottom*h,paint);
            }
            c.restore();
        }
    }

    private void viewer(File file,Bitmap first,int total,int initial) {
        root.removeAllViews();
        boolean redact=tool==Tool.REDACT;
        String filename=names.get(files.indexOf(file));
        readerBar=row();
        readerBar.addView(control(R.drawable.ic_arrow_left,"Back",this::navigateBack));
        LinearLayout caption=column();
        TextView title=text(redact?"Redact PDF":filename,14,INK,true);
        title.setSingleLine();
        title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        caption.addView(title);
        position=text(getString(R.string.page_counter,initial+1,total),12,ACCENT,true);
        position.setSingleLine();
        caption.addView(position,-1,-2);
        caption.setGravity(Gravity.CENTER_VERTICAL);
        caption.setMinimumHeight(dp(48));
        caption.setContentDescription("Go to page");
        tap(caption,()->jumpDialog(total));
        caption.setLayoutParams(new LinearLayout.LayoutParams(0,dp(48),1));
        readerBar.addView(caption);
        if (redact) readerBar.addView(control(R.drawable.ic_layout_grid,"Page thumbnails",()->grid(file,total,0)));
        if (!redact) {
            readerBar.addView(control(R.drawable.ic_search,"Find in PDF",()->readerTools.mode("Find")));
            ImageView export=control(R.drawable.ic_download,"Export",()->{if (readerTools.dirty()) readerTools.saveCopy();else exportMenu(file);});
            export.setImageTintList(android.content.res.ColorStateList.valueOf(ACCENT));
            readerBar.addView(export);
            readerBar.addView(control(R.drawable.ic_ellipsis,"Reader options",()->readerMenu(file)));
        } else readerBar.addView(control(R.drawable.ic_maximize_2,"Fit width",()->preview.fit()));
        root.addView(readerBar);
        root.addView(progress,-1,dp(3));
        progress.setVisibility(View.GONE);
        PageScrubber rail=!redact && total>1?new PageScrubber(this,file,total,previews,p->preview.jump(p),PRIMARY,CARD,INK):null;
        scrubber=rail;
        preview=new PageView(this,previews,file,total,first,p->{
            if(rail!=scrubber || preview==null)return;
            if(rail!=null)rail.page(p);
            if(reading!=null) {
                root.removeCallbacks(checkpoint);
                root.postDelayed(checkpoint,400);
            }
            page=p;
            position.setText(getString(R.string.page_counter,p+1,total));
        });
        if (!redact) preview.tapAction=()->{
            if (readerTools!=null && readerTools.mode.isEmpty()) setReading(!immersive);
        };
        readerBar.setBackgroundColor(CARD);
        readerBar.setElevation(dp(4));
        root.setBackgroundColor(night?0xff0a0912:0xffe5e5f1);
        if(reading!=null)preview.restore(reading);
        FrameLayout viewport=new FrameLayout(this);
        viewport.addView(preview,-1,-1);
        if(rail!=null) {
            rail.setOnClickListener(v->jumpDialog(total));
            rail.page(initial);
            viewport.addView(rail,-1,-1);
        }
        root.addView(viewport,new LinearLayout.LayoutParams(-1,0,1));
        if (!redact) readerTools=new ReaderTools(file,total);
        root.requestApplyInsets();
        page=initial;
        preview.jump(initial);
        if (!redact && !preferences.getBoolean("reader_tip",false)) {
            preferences.edit().putBoolean("reader_tip",true).apply();
            Toast.makeText(this,R.string.reader_hint,Toast.LENGTH_SHORT).show();
        }
        if (redact) {
            LinearLayout controls=row();
            marking=false;
            Button mode=button("Mark",false,()->{});
            mode.setOnClickListener(v->{
                marking=!marking;
                preview.drawing(marking);
                mode.setText(marking?"Pan":"Mark");
                mode.setBackground(shape(marking?SOFT:CARD,16,0));
                if (marking) Toast.makeText(this,"Drag a rectangle to cover content",Toast.LENGTH_SHORT).show();
            });
            controls.addView(mode);
            controls.addView(control(R.drawable.ic_undo_2,"Undo last mark",preview::undo));
            root.addView(controls);
            gap(root);
            root.addView(button("Save redacted PDF",true,()->{
                if (preview.marks().length==0) {error("Tap Mark and cover the content first.");return;}
                submit(tool,preview.marks(),output,n->save());
            }));
        }
    }

    private void jumpDialog(int total) {
        EditText edit=new EditText(this);
        edit.setInputType(InputType.TYPE_CLASS_NUMBER);
        edit.setHint("1 – "+total);
        new AlertDialog.Builder(this).setTitle("Go to page").setView(edit)
                .setPositiveButton("Go",(d,i)->{
                    try {
                        int p=Integer.parseInt(edit.getText().toString());
                        if (p<1 || p>total) throw new NumberFormatException();
                        preview.jump(p-1);
                    } catch(NumberFormatException e){error("Choose a page from 1 to "+total);}
                }).setNegativeButton("Cancel",null).show();
    }

    private LinearLayout panel(String title,boolean tall) {
        if (sheet!=null) sheet.dismiss();
        Dialog dialog=new Dialog(this,android.R.style.Theme_Material_Light_NoActionBar);
        sheet=dialog;
        LinearLayout content=column();
        content.setBackground(shape(PAPER,24,0));
        content.setPadding(dp(16),dp(12),dp(16),dp(16));
        content.setOnApplyWindowInsetsListener((v,insets)->{
            v.setPadding(dp(16),dp(12),dp(16),dp(12)+insets.getSystemWindowInsetBottom());
            return insets;
        });
        if(title==null) {
            dialog.setCancelable(false);
        } else {
            LinearLayout header=row();
            fill(header,text(title,20,INK,true));
            header.addView(control(R.drawable.ic_x,"Close",dialog::dismiss));
            content.addView(header);
        }
        dialog.setContentView(content);
        Window w=dialog.getWindow();
        w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        w.setGravity(Gravity.BOTTOM);
        w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        w.setDimAmount(.4f);
        w.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        dialog.setOnDismissListener(d->{if (sheet==d) sheet=null; if(available!=null)root.post(this::offerRelease);});
        dialog.show();
        int h=root.getHeight()-root.getPaddingTop()-root.getPaddingBottom();
        w.setLayout(Math.min(dp(700),root.getWidth()),tall?(int)(h*.94f):-2);
        reveal(content);
        return content;
    }

    private void menuRow(LinearLayout menu,int icon,String title,Runnable run) {
        LinearLayout line=row();
        line.setMinimumHeight(dp(56));
        line.setPadding(dp(12),0,dp(12),0);
        line.setBackground(shape(CARD,16,LINE));
        line.addView(icon(icon,ACCENT,22),dp(22),dp(22));
        space(line,14);
        fill(line,text(title,15,INK,true));
        line.addView(icon(R.drawable.ic_chevron_right,MUTED,16),dp(16),dp(16));
        tap(line,()->{if (sheet!=null) sheet.dismiss();run.run();});
        menu.addView(line);
        gap(menu);
    }

    private View tabs(int selected,IntConsumer choose) {
        SlidingTabs bar=new SlidingTabs(this,selected,choose,dp(5));
        bar.setBackground(shape(CARD,32,LINE));
        bar.thumb.setBackground(shape(SOFT,27,0));
        int[] ids={R.drawable.ic_house,R.drawable.ic_grid_2x2,R.drawable.ic_star};
        String[] titles={"Home","Tools","Favorites"};
        for(int i=0;i<3;i++) {
            int index=i,color=i==selected?ACCENT:MUTED;
            LinearLayout item=column();
            item.setGravity(Gravity.CENTER);
            item.setMinimumHeight(dp(54));
            item.setSelected(i==selected);
            item.setContentDescription(titles[i]);
            item.addView(icon(ids[i],color,21),dp(21),dp(21));
            space(item,3);
            item.addView(text(titles[i],12,color,i==selected),-2,-2);
            tap(item,()->bar.select(index));
            fill(bar.items,item);
        }
        return bar;
    }

    private static final long NEWS_INTERVAL=TimeUnit.MINUTES.toMillis(30);
    private static final String UPDATES="check_updates", NEWS="check_announcements";
    private LinearLayout announcementSlot;
    private Announcement announcement;
    private long nextNewsCheck;
    private boolean fetchingNews;
    private final Runnable pollNews=this::pollNews;

    private void pollNews() {
        root.removeCallbacks(pollNews);
        if(isFinishing() || isDestroyed() || announcementSlot==null ||
                !preferences.getBoolean("tour_done",false) ||
                !getLifecycle().getCurrentState().isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED))return;
        checkRelease();
        long now=SystemClock.elapsedRealtime();
        if(!preferences.getBoolean(NEWS,true)) {
            if(preferences.getBoolean(UPDATES,true))root.postDelayed(pollNews,NEWS_INTERVAL);
            return;
        }
        if(now<nextNewsCheck) {
            root.postDelayed(pollNews,nextNewsCheck-now);
            return;
        }
        nextNewsCheck=now+NEWS_INTERVAL;
        root.postDelayed(pollNews,NEWS_INTERVAL);
        if(fetchingNews)return;
        fetchingNews=true;
        new Thread(()->{
            Announcement incoming;
            try { incoming=Announcement.latest(); }
            catch(Exception offline) { incoming=null; }
            Announcement result=incoming;
            runOnUiThread(()->{
                fetchingNews=false;
                if(isFinishing() || isDestroyed() || !preferences.getBoolean(NEWS,true))return;
                setAnnouncement(result);
            });
        },"Announcement check").start();
    }

    private void newsSettings() {
        boolean[] choices={preferences.getBoolean(UPDATES,true),preferences.getBoolean(NEWS,true)};
        new AlertDialog.Builder(this).setTitle("Updates and announcements")
                .setMultiChoiceItems(new String[]{"Check GitHub for APK updates","Show announcements from GitHub"},
                        choices,(dialog,index,checked)->choices[index]=checked)
                .setPositiveButton("Save",(dialog,which)->{
                    preferences.edit().putBoolean(UPDATES,choices[0]).putBoolean(NEWS,choices[1]).apply();
                    if(!choices[0])available=null;
                    if(!choices[1]) {
                        nextNewsCheck=0;
                        setAnnouncement(null);
                    }
                    pollNews();
                }).setNegativeButton("Cancel",null).show();
    }

    private void dismissAnnouncement(Announcement a) {
        preferences.edit().putString("seen_announcement",a.id()).apply();
        if("star".equals(a.kind()))StarReminder.dismiss(this);
        setAnnouncement(null);
    }

    void setAnnouncement(Announcement current) {
        announcement=current;
        showAnnouncement();
    }

    private void showAnnouncement() {
        if(announcementSlot==null)return;
        announcementSlot.removeAllViews();
        Announcement a=announcement;
        if(a==null || a.id().equals(preferences.getString("seen_announcement",""))
                || !preferences.getBoolean(NEWS,true))return;
        boolean star="star".equals(a.kind());
        if(star && preferences.getBoolean("support_seen",false))return;
        gap(announcementSlot);
        LinearLayout card=column(), heading=row();
        card.setBackground(shape(CARD,18,LINE));
        card.setPadding(dp(16),dp(4),dp(8),dp(14));
        heading.addView(icon(star?R.drawable.ic_star:R.drawable.ic_file_text,ACCENT,20),dp(20),dp(20));
        space(heading,9);
        fill(heading,text(a.title(),16,INK,true));
        heading.addView(control(R.drawable.ic_x,"Dismiss announcement",()->dismissAnnouncement(a)));
        card.addView(heading);
        TextView message=text(a.text(),14,MUTED,false);
        message.setPadding(0,0,dp(8),0);
        card.addView(message);
        if(!a.url().isEmpty()) {
            gap(card);
            String label=star?"Open GitHub":"Open "+Uri.parse(a.url()).getHost();
            card.addView(button(label,false,()->{
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(a.url())).addCategory(Intent.CATEGORY_BROWSABLE));
                    dismissAnnouncement(a);
                } catch(ActivityNotFoundException e) { error("A browser is needed to open the link."); }
            }));
        }
        announcementSlot.addView(card);
    }

    private boolean checkingRelease;
    private ReleaseCheck.Update available;

    private File countedFile;
    private final androidx.activity.result.ActivityResultLauncher<String> notificationPermission=
            registerForActivityResult(new androidx.activity.result.contract.ActivityResultContracts.RequestPermission(),
                    granted->finishReminder(granted));

    private void openRepository() {
        try {
            startActivity(StarReminder.repository());
            StarReminder.dismiss(this);
        } catch(ActivityNotFoundException e) {
            error("Open github.com/badgujarkunal93-blip/rustpdf in a browser.");
        }
    }

    private void offerStar() {
        if(!preferences.getBoolean(NEWS,true) || (announcementSlot!=null && announcementSlot.getChildCount()>0)
                || !StarReminder.due(preferences) || isFinishing() || isDestroyed() || !hasWindowFocus()
                || tool!=null || tab!=0 || running || sheet!=null || available!=null)return;
        StarReminder.dismiss(this);
        LinearLayout content=introCard();
        Dialog prompt=sheet;
        prompt.setCancelable(true);
        prompt.setCanceledOnTouchOutside(true);
        gap(content);
        content.addView(icon(R.drawable.ic_star,ACCENT,36),dp(44),dp(44));
        space(content,12);
        content.addView(centered("Finding RustPDF useful?",21,INK,true));
        gap(content);
        content.addView(centered("A star on GitHub helps others discover RustPDF. Open the project and tap Star if you would like to support it.",15,MUTED,false));
        space(content,16);
        content.addView(button("Open GitHub",true,()->{prompt.dismiss();openRepository();}));
        content.addView(button("Remind me tomorrow",false,()->{
            prompt.dismiss();
            if(Build.VERSION.SDK_INT>=33)
                notificationPermission.launch(android.Manifest.permission.POST_NOTIFICATIONS);
            else finishReminder(true);
        }));
        content.addView(button("No thanks",false,prompt::dismiss));
    }

    private void finishReminder(boolean granted) {
        boolean scheduled=granted && StarReminder.schedule(this);
        Toast.makeText(this,scheduled?"One reminder scheduled for tomorrow":"No notification scheduled",Toast.LENGTH_SHORT).show();
    }

    private void checkRelease() {
        long elapsed=System.currentTimeMillis()-preferences.getLong("release_checked",0);
        if(!preferences.getBoolean(UPDATES,true) || available!=null || checkingRelease || (elapsed>=0 && elapsed<TimeUnit.DAYS.toMillis(1)))return;
        checkingRelease=true;
        new Thread(()->{
            try {
                String version=getPackageManager().getPackageInfo(getPackageName(),0).versionName;
                ReleaseCheck.Update found=ReleaseCheck.latest(version);
                runOnUiThread(()->{
                    checkingRelease=false;
                    if(isFinishing() || isDestroyed() || !preferences.getBoolean(UPDATES,true))return;
                    if(found==null || found.version().equals(preferences.getString("skip_release",""))) {
                        releaseChecked();
                        return;
                    }
                    available=found;
                    offerRelease();
                });
            } catch(Exception unavailable) {
                // Offline and rate-limited launches should leave the reader untouched.
                runOnUiThread(()->checkingRelease=false);
            }
        },"Release check").start();
    }

    private void releaseChecked() {
        preferences.edit().putLong("release_checked",System.currentTimeMillis()).apply();
    }

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if(focused && available!=null)root.post(this::offerRelease);
    }

    private void offerRelease() {
        if(available==null || !hasWindowFocus() || isFinishing() || isDestroyed() ||
                running || tool!=null || sheet!=null)return;
        ReleaseCheck.Update update=available;
        available=null;
        LinearLayout content=introCard();
        Dialog prompt=sheet;
        gap(content);
        content.addView(brandTile(18),dp(64),dp(64));
        space(content,16);
        content.addView(centered("RustPDF "+update.version()+" is available",22,INK,true));
        gap(content);
        content.addView(centered("Download the update from GitHub, then open the APK to install it.",15,MUTED,false));
        space(content,20);
        content.addView(button("Download update",true,()->{
            try {
                startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(update.url())));
                releaseChecked();
                prompt.dismiss();
            } catch(ActivityNotFoundException e) {error("A browser is needed to download the update.");}
        }));
        content.addView(button("Remind me tomorrow",false,()->{releaseChecked();prompt.dismiss();}));
        content.addView(button("Skip this version",false,()->{
            preferences.edit().putString("skip_release",update.version()).apply();
            releaseChecked();
            prompt.dismiss();
        }));
    }

    private void welcome() {
        if(isFinishing() || isDestroyed() || tool!=null || sheet!=null)return;
        if(!preferences.getBoolean("tour_done",false)) tour(0);
        else {pollNews();suggestDefault();}
    }

    private void finishTour() {
        preferences.edit().putBoolean("tour_done",true).apply();
        sheet.dismiss();
        pollNews();
        suggestDefault();
    }

    private LinearLayout introCard() {
        LinearLayout panel=panel(null,false);
        Window window=sheet.getWindow();
        window.setGravity(Gravity.CENTER);
        window.setDimAmount(.58f);
        window.setLayout(Math.min(dp(432),root.getWidth()-dp(28)),-2);
        panel.setBackground(shape(CARD,28,0));
        panel.setOnApplyWindowInsetsListener(null);
        panel.setPadding(dp(18),dp(12),dp(18),dp(16));
        ScrollView scroll=new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout content=column();
        content.setGravity(Gravity.CENTER_HORIZONTAL);
        scroll.addView(content);
        panel.addView(scroll);
        return content;
    }

    private TextView centered(String value,int size,int color,boolean bold) {
        TextView label=text(value,size,color,bold);
        label.setGravity(Gravity.CENTER);
        label.setLineSpacing(dp(2),1);
        return label;
    }

    private void artLayer(FrameLayout art,View part,int width,int height,int x,int y,float tilt) {
        FrameLayout.LayoutParams params=new FrameLayout.LayoutParams(dp(width),dp(height),Gravity.CENTER);
        part.setTranslationX(dp(x));
        part.setTranslationY(dp(y));
        part.setRotation(tilt);
        art.addView(part,params);
    }

    private ImageView brandTile(int radius) {
        ImageView tile=new ImageView(this);
        tile.setImageResource(R.drawable.brand);
        tile.setBackground(shape(PRIMARY,radius,0));
        return tile;
    }

    private void enterArt(View view,int delay) {
        if(!android.animation.ValueAnimator.areAnimatorsEnabled())return;
        view.setScaleX(.84f);
        view.setScaleY(.84f);
        view.setAlpha(0);
        view.animate().scaleX(1).scaleY(1).alpha(1).setStartDelay(delay).setDuration(280)
                .setInterpolator(new android.view.animation.DecelerateInterpolator()).start();
    }

    private FrameLayout introArt(int scene) {
        FrameLayout art=new FrameLayout(this);
        art.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        GradientDrawable wash=new GradientDrawable(GradientDrawable.Orientation.TL_BR,
                night?new int[]{0xff352c61,0xff242a44}:new int[]{0xffe6e1ff,0xffedf6ff});
        wash.setCornerRadius(dp(21));
        art.setBackground(wash);
        art.setClipToOutline(true);
        for(int size:new int[]{246,184,124}) {
            View ring=new View(this);
            GradientDrawable circle=shape(0x10ffffff,size,0);
            circle.setStroke(dp(1),night?0x20ffffff:0xb0ffffff);
            ring.setBackground(circle);
            artLayer(art,ring,size,size,0,0,0);
        }
        if(scene==0) {
            for(int i:new int[]{-1,1,0}) {
                View paper=new View(this);
                paper.setBackground(shape(i==0?Color.WHITE:i<0?0xffafa1fa:0xff8671ed,12,0));
                artLayer(art,paper,78,94,i*18,Math.abs(i)*4,i*15);
            }
            TextView pdf=centered("PDF",15,Color.WHITE,true);
            pdf.setBackground(shape(0xff6445db,7,0));
            artLayer(art,pdf,52,26,0,-17,0);
            for(int i=0;i<3;i++){
                View line=new View(this);
                line.setBackground(shape(0xffdad5f5,2,0));
                artLayer(art,line,i==2?32:50,4,i==2?-9:0,8+i*10,0);
            }
            for(int i:new int[]{-1,1}) {
                ImageView badge=icon(i<0?R.drawable.ic_book_open:R.drawable.ic_shield_check,
                        i<0?0xff6241d9:0xff087966,24);
                badge.setPadding(dp(10),dp(10),dp(10),dp(10));
                badge.setBackground(shape(i<0?Color.WHITE:0xffc1f5e5,15,0));
                badge.setElevation(dp(3));
                artLayer(art,badge,44,44,i*75,i*27,i*9);
                enterArt(badge,i<0?70:145);
            }
        } else if(scene==2) {
            ImageView file=icon(R.drawable.ic_file_text,0xff6647de,32);
            file.setPadding(dp(13),dp(13),dp(13),dp(13));
            file.setBackground(shape(Color.WHITE,18,0));
            artLayer(art,file,58,58,-60,0,-7);
            ImageView arrow=icon(R.drawable.ic_arrow_right,ACCENT,24);
            artLayer(art,arrow,24,24,0,0,0);
            ImageView brand=brandTile(18);
            artLayer(art,brand,60,60,60,0,0);
            enterArt(file,40);
            enterArt(arrow,110);
            enterArt(brand,175);
        }
        return art;
    }

    private void tour(int step) {
        boolean first=step==0;
        LinearLayout content=introCard();
        LinearLayout heading=row();
        heading.addView(brandTile(10),dp(34),dp(34));
        space(heading,9);
        fill(heading,text("RustPDF",18,INK,true));
        heading.addView(button("Skip",false,this::finishTour));
        content.addView(heading);
        gap(content);
        FrameLayout art=introArt(step);
        content.addView(art,-1,dp(158));
        space(content,18);
        LinearLayout progress=row();
        progress.setGravity(Gravity.CENTER);
        for(int i=0;i<2;i++) {
            View dot=new View(this);
            dot.setBackground(shape(i==step?PRIMARY:LINE,4,0));
            progress.addView(dot,dp(i==step?24:7),dp(7));
            if(i==0)space(progress,5);
        }
        progress.setContentDescription(first?"Step 1 of 2":"Step 2 of 2");
        content.addView(progress);
        space(content,14);
        content.addView(centered(first?"Your PDFs, offline":"Slide to switch tabs",24,INK,true));
        gap(content);
        content.addView(centered(first?"Open a PDF from Home to read or edit it. Your files stay on this device.":
                "Slide across the bar above or tap a tab. Try moving from Home to Favorites.",15,MUTED,false));
        if(!first) {
            space(content,14);
            FrameLayout demo=new FrameLayout(this);
            TextView hint=centered("",14,ACCENT,true);
            IntConsumer change=new IntConsumer(){
                public void accept(int index){
                    demo.removeAllViews();
                    demo.addView(tabs(index,this));
                    hint.setText(new String[]{"Home has shortcuts to common tools.","Tools shows all 30 PDF tools.","Your starred tools appear in Favorites."}[index]);
                    reveal(hint);
                }
            };
            change.accept(0);
            FrameLayout.LayoutParams bounds=new FrameLayout.LayoutParams(-1,-2,Gravity.CENTER);
            bounds.setMargins(dp(10),0,dp(10),0);
            art.addView(demo,bounds);
            enterArt(demo,60);
            hint.setMinLines(2);
            content.addView(hint);
        }
        space(content,20);
        LinearLayout actions=row();
        if(!first){
            actions.addView(control(R.drawable.ic_arrow_left,"Back",()->tour(0)));
            space(actions,8);
        }
        fill(actions,button(first?"Continue":"Get started",true,()->{
            if(first)tour(1); else finishTour();
        }));
        content.addView(actions);
    }

    private void suggestDefault() {
        if(preferences.getBoolean("hide_default",false))return;
        ComponentName handler=pdfHandler();
        if(handler!=null && getPackageName().equals(handler.getPackageName()))return;
        LinearLayout content=introCard();
        Dialog prompt=sheet;
        gap(content);
        content.addView(introArt(2),-1,dp(116));
        space(content,20);
        content.addView(centered("Open PDFs in RustPDF",23,INK,true));
        gap(content);
        content.addView(centered("Open files directly from other apps without choosing a viewer each time.",15,MUTED,false));
        space(content,16);
        LinearLayout tip=row();
        tip.setBackground(shape(SOFT,16,0));
        tip.setPadding(dp(14),dp(12),dp(14),dp(12));
        tip.addView(icon(R.drawable.ic_files,ACCENT,22),dp(22),dp(22));
        space(tip,12);
        fill(tip,text("Choose a PDF, then select RustPDF and tap Always when Android asks.",14,INK,false));
        content.addView(tip);
        space(content,18);
        content.addView(button("Set as default PDF viewer",true,()->{prompt.dismiss();
            if(handler!=null && !"android".equals(handler.getPackageName()))defaultViewer();
            else pickDefaultPdf();}));
        gap(content);
        Button later=button("Remind me later",false,prompt::dismiss);
        later.setBackground(shape(SOFT,17,0));
        content.addView(later);

        Button never=button("Don't show again",false,()->{
            preferences.edit().putBoolean("hide_default",true).apply();
            prompt.dismiss();
        });
        never.setTextColor(MUTED);
        never.setTextSize(14);
        never.setTypeface(Typeface.DEFAULT);
        content.addView(never);
    }

    private void pickDefaultPdf() {
        try {
            startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf"),3);
        } catch(ActivityNotFoundException e) {error("Open a PDF in Files and choose RustPDF, then Always.");}
    }

    private void defaultViewer() {
        new AlertDialog.Builder(this).setTitle("Use RustPDF by default")
                .setMessage("Open a PDF from Files. Choose RustPDF and tap Always if Android asks. If a different reader opens automatically, go to Settings → Apps, select that reader, then Open by default → Clear defaults. Some file managers use their own viewer.")
                .setPositiveButton("Choose PDF",(d,i)->pickDefaultPdf())
                .setNeutralButton("App settings",(d,i)->startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_APPLICATIONS_SETTINGS)))
                .setNegativeButton("Close",null).show();
    }

    private void readerMenu(File file) {
        LinearLayout menu=panel("Reader options",false);
        menuRow(menu,R.drawable.ic_maximize_2,"Fit width",()->preview.fit());
        menuRow(menu,R.drawable.ic_book_open,"Full screen",()->{readerTools.toolbar();setReading(true);});
        menuRow(menu,R.drawable.ic_file_output,"Extract this page",()->use(Tool.EXTRACT,file));
        menuRow(menu,R.drawable.ic_rotate_cw,"Rotate pages",()->use(Tool.ROTATE,file));
        menuRow(menu,R.drawable.ic_settings,"Set default PDF viewer",this::defaultViewer);
    }

    private void exportMenu(File file) {
        LinearLayout menu=panel("Export",false);
        menuRow(menu,R.drawable.ic_download,"Save a PDF copy",()->{
            exporting=true;
            startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).setType("application/pdf")
                    .addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_TITLE,"RustPDF-copy.pdf"),2);
        });
        menuRow(menu,R.drawable.ic_file_image,"Export as images",()->use(Tool.RENDER,file));
        menuRow(menu,R.drawable.ic_file_text,"Export text",()->use(Tool.TEXT,file));
        menuRow(menu,R.drawable.ic_file_output,"Extract pages",()->use(Tool.EXTRACT,file));
        menuRow(menu,R.drawable.ic_grid_2x2,"All 30 tools",()->actions(file));
    }

    private void actions(File file) {
        LinearLayout menu=panel("Tools for this PDF",true);
        EditText filter=new EditText(this);
        filter.setSingleLine(true);
        filter.setTextSize(16);
        filter.setTextColor(INK);
        filter.setHintTextColor(MUTED);
        filter.setHint("Search 30 tools");
        filter.setPadding(dp(16),dp(12),dp(16),dp(12));
        filter.setBackground(shape(CARD,16,LINE));
        menu.addView(filter);
        gap(menu);
        ScrollView scroller=new ScrollView(this);
        LinearLayout options=column();
        scroller.addView(options);
        menu.addView(scroller,new LinearLayout.LayoutParams(-1,0,1));
        for (Tool t:Tool.values()) {
            LinearLayout line=row();
            line.setBackground(shape(CARD,18,LINE));
            line.setPadding(dp(10),dp(8),dp(10),dp(8));
            line.addView(toolIcon(t,40,24));
            space(line,12);
            fill(line,text(t==Tool.IMAGES?"Images to PDF · Choose images":t.title,15,INK,true));
            line.addView(icon(R.drawable.ic_chevron_right,MUTED,18),dp(18),dp(18));
            tap(line,()->{sheet.dismiss();if(t!=Tool.VIEW) use(t,file);});
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);
            lp.bottomMargin=dp(7);
            options.addView(line,lp);
        }
        filter.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence s,int a,int b,int c){}
            public void afterTextChanged(Editable s){}
            public void onTextChanged(CharSequence s,int a,int b,int c) {
                String q=s.toString().trim().toLowerCase(Locale.ROOT);
                for (Tool t:Tool.values()) options.getChildAt(t.ordinal()).setVisibility(
                        t.title.toLowerCase(Locale.ROOT).contains(q)?View.VISIBLE:View.GONE);
                scroller.scrollTo(0,0);
            }
        });
    }

    private void use(Tool choice,File file) {
        if (readerTools!=null && readerTools.dirty()) {
            readerTools.leave(()->use(choice,file));
            return;
        }
        if (original==null) {
            original=file;
            originalName=names.get(files.indexOf(file));
            returnPage=preview==null?0:preview.page();
        }
        if (choice==Tool.IMAGES) {
            switchTool(choice);
            return;
        }
        switchTool(choice);
        files.add(file);
        names.add(originalName);
        if (pageField!=null && (choice==Tool.EXTRACT || choice==Tool.REMOVE || choice==Tool.ROTATE || choice==Tool.SIGN))
            pageField.setText(String.valueOf(returnPage+1));
        refreshFiles();
    }

    private void switchTool(Tool next) {
        saveReading();
        reading=null;
        scrubber=null;
        previews.clear();
        files.clear();names.clear();fields.clear();
        preview=null;firstInput=null;pageField=null;
        tool=next;
        quickRead=false;
        output=new File(folder,"result."+tool.extension());
        buildForm();
    }

    private void returnToReader() {
        File file=original;
        String name=originalName;
        original=null;
        switchTool(Tool.VIEW);
        files.add(file);names.add(name);
        refreshFiles();
        read(file,returnPage);
    }

    private void pagePicker(boolean edit) {
        if (files.isEmpty()) {error("Choose a PDF first.");return;}
        File file=files.get(0);
        int n=previews.count(file);
        if (n>0) grid(file,n,edit?2:1);
        else previews.load(this,file,0,220,(b,total,problem)->{
            if (b==null) error(problem);
            else grid(file,total,edit?2:1);
        });
    }

    private static final class Tile extends RecyclerView.ViewHolder {
        final ImageView picture;
        final TextView caption;
        Tile(LinearLayout v,ImageView picture,TextView caption) {
            super(v);
            this.picture=picture;this.caption=caption;
        }
    }

    // Mode 0 jumps, mode 1 selects a range, mode 2 edits page order and rotation.
    private void grid(File file,int total,int mode) {
        ArrayList<Integer> order=new ArrayList<>();
        BitSet selected=new BitSet();
        HashMap<Integer,Integer> rotations=new HashMap<>();
        if (mode!=0 && !pageField.getText().toString().trim().isEmpty()) {
            try {
                for (String part:pageField.getText().toString().split(",")) {
                    String[] pair=part.trim().split(mode==2?":":"-");
                    int n=Integer.parseInt(pair[0].trim())-1;
                    if (n<0 || n>=total) throw new NumberFormatException();
                    if (mode==2) {
                        order.add(n);
                        if (pair.length>1) rotations.put(n,Integer.parseInt(pair[1]));
                    } else {
                        int end=pair.length>1?Integer.parseInt(pair[1].trim()):n+1;
                        if (end<=n || end>total) throw new NumberFormatException();
                        selected.set(n,end);
                    }
                }
            } catch (NumberFormatException e) {order.clear();selected.clear();rotations.clear();}
        }
        if (order.isEmpty()) for (int i=0;i<total;i++) order.add(i);
        LinearLayout menu=panel(mode==0?"Pages":mode==1?"Select pages":"Organize pages",true);
        Dialog dialog=sheet;
        TextView summary=label("",14,MUTED);
        menu.addView(summary);
        Runnable update=()->summary.setText(mode==0?total+" pages · Tap to open":
                mode==1?selected.cardinality()+" of "+total+" selected":
                order.size()+" pages · Hold to drag. Tap to rotate or remove.");
        update.run();
        RecyclerView grid=new RecyclerView(this);
        int columns=Math.max(2,Math.min(5,getResources().getConfiguration().screenWidthDp/114));
        grid.setLayoutManager(new GridLayoutManager(this,columns));
        RecyclerView.Adapter<Tile> adapter=new RecyclerView.Adapter<Tile>() {
            public int getItemCount(){return order.size();}
            public Tile onCreateViewHolder(ViewGroup parent,int type) {
                LinearLayout tile=column();
                RecyclerView.LayoutParams lp=new RecyclerView.LayoutParams(-1,-2);
                lp.setMargins(dp(4),dp(4),dp(4),dp(4));
                tile.setLayoutParams(lp);
                tile.setPadding(dp(7),dp(7),dp(7),dp(6));
                ImageView thumb=new ImageView(MainActivity.this);
                thumb.setScaleType(ImageView.ScaleType.FIT_CENTER);
                tile.addView(thumb,-1,dp(121));
                TextView caption=text("",13,INK,true);
                caption.setGravity(Gravity.CENTER);
                caption.setMinimumHeight(dp(30));
                tile.addView(caption);
                return new Tile(tile,thumb,caption);
            }
            public void onViewRecycled(Tile tile) {
                previews.cancel(tile);
                tile.picture.setImageDrawable(null);
            }
            public void onBindViewHolder(Tile tile,int index) {
                int p=order.get(index);
                int angle=rotations.getOrDefault(p,0);
                boolean active=mode==0?p==preview.page():mode==1 && selected.get(p);
                tile.itemView.setBackground(shape(active?SOFT:CARD,14,active?ACCENT:LINE));
                tile.picture.setImageDrawable(null);
                tile.picture.setRotation(angle);
                tile.picture.setScaleX(angle%180==0?1:.65f);
                tile.picture.setScaleY(angle%180==0?1:.65f);
                tile.caption.setText(getString(R.string.thumbnail,active?getString(R.string.selected_page):"",
                        p+1,angle==0?"":getString(R.string.rotation_angle,angle)));
                tile.caption.setTextColor(active?ACCENT:INK);
                previews.load(tile,file,p,220,(b,n,err)->{
                    if (dialog.isShowing()) tile.picture.setImageBitmap(b);
                });
                tap(tile.itemView,()->{
                    int at=tile.getBindingAdapterPosition();
                    if (at<0) return;
                    if (mode==0) { dialog.dismiss();preview.jump(p); }
                    else if (mode==1) { selected.flip(p);notifyItemChanged(at);update.run(); }
                    else {
                        new AlertDialog.Builder(MainActivity.this).setTitle("Page "+(p+1))
                                .setItems(new String[]{"Rotate 90°","Move to first","Move to last","Remove page"},(d,i)->{
                                    if(i==0){rotations.put(p,(angle+90)%360);notifyItemChanged(at);}
                                    else if(i==3){
                                        if(order.size()==1){error("Keep at least one page.");return;}
                                        order.remove(at);notifyItemRemoved(at);
                                    } else {
                                        int dest=i==1?0:order.size()-1;
                                        order.add(dest,order.remove(at));notifyItemMoved(at,dest);
                                    }
                                    update.run();
                                }).show();
                    }
                });
            }
        };
        grid.setAdapter(adapter);
        if (mode==2) {
            new ItemTouchHelper(new ItemTouchHelper.SimpleCallback(ItemTouchHelper.UP|ItemTouchHelper.DOWN|
                    ItemTouchHelper.LEFT|ItemTouchHelper.RIGHT,0){
                @Override public boolean onMove(RecyclerView r,RecyclerView.ViewHolder from,RecyclerView.ViewHolder to) {
                    int a=from.getBindingAdapterPosition(),b=to.getBindingAdapterPosition();
                    if(a<0||b<0)return false;
                    order.add(b,order.remove(a));
                    adapter.notifyItemMoved(a,b);
                    return true;
                }
                @Override public void onSwiped(RecyclerView.ViewHolder holder,int direction) {}
            }).attachToRecyclerView(grid);
        }
        menu.addView(grid,new LinearLayout.LayoutParams(-1,0,1));
        if(mode==0) grid.scrollToPosition(preview.page());
        else {
            gap(menu);
            LinearLayout footer=row();
            footer.addView(button(mode==2?"Reset":"All",false,()->{
                int previousSize=order.size();
                if (mode==2) {
                    order.clear();rotations.clear();
                    for(int i=0;i<total;i++) order.add(i);
                } else if (selected.cardinality()==total) selected.clear();
                else selected.set(0,total);
                if (previousSize<order.size()) adapter.notifyItemRangeInserted(previousSize,order.size()-previousSize);
                if (previousSize>order.size()) adapter.notifyItemRangeRemoved(order.size(),previousSize-order.size());
                adapter.notifyItemRangeChanged(0,Math.min(previousSize,order.size()));
                update.run();
            }));
            space(footer,8);
            fill(footer,button(mode==2?"Apply order":"Use pages",true,()->{
                StringJoiner spec=new StringJoiner(",");
                if (mode==2) {
                    for (int p:order) {
                        int angle=rotations.getOrDefault(p,0);
                        spec.add((p+1)+(angle==0?"":":"+angle));
                    }
                } else {
                    if (selected.isEmpty()) {error("Select at least one page.");return;}
                    for (int p=selected.nextSetBit(0);p>=0;) {
                        int end=selected.nextClearBit(p);
                        spec.add(end==p+1?""+(p+1):(p+1)+"-"+end);
                        p=selected.nextSetBit(end);
                    }
                }
                pageField.setText(spec.toString());
                dialog.dismiss();
            }));
            menu.addView(footer);
        }
    }

    private void busy(boolean value) {
        running=value;
        progress.setVisibility(value?View.VISIBLE:preview==null?View.INVISIBLE:View.GONE);
        if (preview!=null) preview.setEnabled(!value);
        if (value) getWindow().setFlags(WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE,WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE);
    }

    private void error(String text) {
        if (!isDestroyed() && !isFinishing()) new AlertDialog.Builder(this).setTitle("Unable to finish")
                .setMessage(text==null?"Check your file and available storage.":text).setPositiveButton("OK",null).show();
    }

    private void background(Callable<Runnable> work) {
        busy(true);
        int id=++sequence;
        io.execute(()->{
            try {
                Runnable update=work.call();
                runOnUiThread(()->{if (id==sequence) { busy(false); update.run(); }});
            } catch (Exception | OutOfMemoryError e) {
                runOnUiThread(()->{if (id==sequence) {
                        busy(false);
                        if(quickRead)home();
                        error(e.getMessage());
                    }});
            }
        });
    }

    private final ServiceConnection connection=new ServiceConnection() {
        public void onServiceConnected(ComponentName name,IBinder binder) {
            service=new Messenger(binder);
            send();
        }
        public void onServiceDisconnected(ComponentName name) { failed(); }
        public void onBindingDied(ComponentName name) { failed(); }
    };

    private void failed() {
        boolean active=pending!=null;
        disconnect();
        if (active) {
            sequence++;
            busy(false);
            error("The PDF worker stopped. Try a smaller file or fewer pages.");
        }
    }

    private void disconnect() {
        if (bound) unbindService(connection);
        bound=false;
        service=null;
        pending=null;
    }

    private void send() {
        if (pending==null) return;
        try { service.send(pending); } catch (RemoteException e) { failed(); }
    }

    private void submit(Tool operation,String[] args,File dest,IntConsumer done) {
        busy(true);
        int id=++sequence;
        pending=Message.obtain();
        Bundle b=pending.getData();
        b.putString("tool",operation.name());
        b.putStringArray("args",args);
        b.putStringArray("files",files.stream().map(File::getPath).toArray(String[]::new));
        b.putString("out",dest.getPath());
        pending.replyTo=new Messenger(new Handler(getMainLooper(),msg->{
            if (id!=sequence) return true;
            pending=null;
            busy(false);
            String problem=msg.getData().getString("error");
            if (operation!=Tool.VIEW) disconnect();
            if (problem!=null) error(problem);
            else done.accept(msg.arg1);
            return true;
        }));
        int size = 0;
        for (String arg : args) size += arg.length();
        if (size>100000) { pending=null; busy(false); error("Too many options for one job"); return; }
        if (service!=null) send();
        else {
            bound=bindService(new Intent(this,JobService.class),connection,BIND_AUTO_CREATE);
            if (!bound) failed();
        }
    }

    private void releaseJob() {
        if (readerTools!=null) readerTools.close();
        finishRemoval(false);
        saveReading();
        reading=null;
        readerUri=null;
        scrubber=null;
        if (loading!=null) {loading.dismiss();loading=null;}
        sequence++;
        previews.clear();
        if(sheet!=null) sheet.dismiss();
        original=null;originalName=null;pageField=null;firstInput=null;form=null;external=false;exporting=false;
        disconnect();
        if (folder!=null) {
            File dir=folder;
            io.execute(()->Engine.clear(dir));
        }
        folder=null;
        files.clear();
        fields.clear();
        names.clear();
        preview=null;

        list=null;
        action=null;
        add=null;
        position=null;
    }

    private void navigateBack() {
        if (loading!=null) {cancelPreview();return;}
        if (running && pending==null) return;
        if (immersive) {setReading(false);return;}
        if (readerTools!=null && !readerTools.mode.isEmpty()) {readerTools.toolbar();return;}
        if (readerTools!=null && readerTools.dirty()) {readerTools.leave(this::navigateBack);return;}
        if (tool==null && tab!=0) section(0,false);
        else if (tool==null) finishAfterTransition();
        else if (running || (preview!=null && preview.marks().length>0)) {
            new AlertDialog.Builder(this).setMessage("Discard this job and return to tools?")
                    .setPositiveButton("Discard",(d,i)->{busy(false);home();}).setNegativeButton("Stay",null).show();
        } else if (original!=null && !running) returnToReader();
        else if (external) finish();
        else home();
    }

    @Override public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (previews!=null) previews.trim();
    }

    @Override protected void onDestroy() {
        releaseJob();
        io.shutdown();
        super.onDestroy();
    }
}

