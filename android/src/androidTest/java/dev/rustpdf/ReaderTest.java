package dev.rustpdf;

import android.app.Instrumentation;
import android.content.*;
import android.graphics.*;
import android.os.SystemClock;
import android.view.*;
import android.widget.TextView;
import androidx.test.platform.app.InstrumentationRegistry;
import org.junit.Test;
import java.io.File;
import static org.junit.Assert.*;

public class ReaderTest {
    private final Instrumentation instrumentation=InstrumentationRegistry.getInstrumentation();
    private final Context context=instrumentation.getTargetContext();

    private static void fingers(View reader,long down,int dt,int action,float span) {
        int n=span==0?1:2;
        MotionEvent.PointerProperties[] props=new MotionEvent.PointerProperties[n];
        MotionEvent.PointerCoords[] coords=new MotionEvent.PointerCoords[n];
        for(int i=0;i<n;i++) {
            props[i]=new MotionEvent.PointerProperties();
            props[i].id=i;
            props[i].toolType=MotionEvent.TOOL_TYPE_FINGER;
            coords[i]=new MotionEvent.PointerCoords();
            coords[i].x=(reader instanceof PageView?reader.getWidth()/2f:360)+(i==0?-1:1)*span/2;
            coords[i].y=350;
            coords[i].pressure=1;
        }
        MotionEvent event=MotionEvent.obtain(down,down+dt,action,n,props,coords,0,0,1,1,0,0,
                InputDevice.SOURCE_TOUCHSCREEN,0);
        reader.dispatchTouchEvent(event);
        event.recycle();
    }

    private static void draw(PageView page) { draw(page,720); }

    private static void draw(PageView page,int width) {
        page.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(1000,View.MeasureSpec.EXACTLY));
        page.layout(0,0,720,1000);
    }

    @Test public void pinchEnlargesPage() {
        instrumentation.runOnMainSync(()->{
            Previews previews=new Previews(context);
            try {
                Bitmap stub=Bitmap.createBitmap(50,72,Bitmap.Config.ARGB_8888);
                PageView reader=new PageView(context,previews,new File(context.getCacheDir(),"fixture.pdf"),120,stub,i->{});
                // Begin above Android's device-specific two-finger threshold.
                ViewConfiguration config=ViewConfiguration.get(context);
                int minimum=android.os.Build.VERSION.SDK_INT>=29?
                        config.getScaledMinimumScalingSpan():
                        Math.round(210*context.getResources().getDisplayMetrics().density);
                int start=Math.max(180,minimum+2*config.getScaledTouchSlop());
                int width=Math.max(720,3*start);
                draw(reader,width);
                int initial=reader.getChildAt(0).getHeight();
                long t=SystemClock.uptimeMillis();
                fingers(reader,t,0,MotionEvent.ACTION_DOWN,0);
                fingers(reader,t,20,MotionEvent.ACTION_POINTER_DOWN|256,start);
                for(int step=1;step<=8;step++) {
                    fingers(reader,t,20+step*20,MotionEvent.ACTION_MOVE,start*(1+step/5f));
                    draw(reader,width);
                }
                fingers(reader,t,200,MotionEvent.ACTION_POINTER_UP|256,start*2.6f);
                fingers(reader,t,210,MotionEvent.ACTION_UP,0);
                draw(reader,width);
                int enlarged=reader.getChildAt(0).getHeight();
                assertTrue("Pinch should enlarge the page: "+initial+" -> "+enlarged+
                        ", minSpan="+minimum,enlarged>initial*1.4f);
                assertTrue(reader.getChildCount()<6);
            } finally {previews.clear();}
        });
    }

    @Test public void doubleTapAndPlacement() throws Exception {
        Previews previews=new Previews(context);
        int[] before={0};
        PageView[] view=new PageView[1];
        instrumentation.runOnMainSync(()->{
            Bitmap page=Bitmap.createBitmap(100,150,Bitmap.Config.ARGB_8888);
            Bitmap signature=Bitmap.createBitmap(100,50,Bitmap.Config.ARGB_8888);
            Point points=new Point(400,600);
            int[] margins={10,20,30,40};
            PlacementView crop=new PlacementView(context,page,points,null,margins);
            assertArrayEquals(margins,crop.values(1));
            int[] position={3,75,10,140};
            PlacementView mark=new PlacementView(context,page,points,signature,position);
            assertArrayEquals(position,mark.values(3));
            mark.layout(0,0,480,700);
            mark.draw(new Canvas(Bitmap.createBitmap(480,700,Bitmap.Config.ARGB_8888)));
            long t=SystemClock.uptimeMillis();
            MotionEvent down=MotionEvent.obtain(t,t,0,65,70,0);
            mark.dispatchTouchEvent(down);
            down.recycle();
            assertTrue(mark.values(3)[1]<position[1]);
            assertTrue(mark.values(3)[2]>position[2]);
            fingers(mark,t,20,MotionEvent.ACTION_POINTER_DOWN|256,80);
            fingers(mark,t,40,MotionEvent.ACTION_MOVE,160);
            assertEquals(280,mark.widthPoints());
            int[] beforeLift=mark.values(3);
            fingers(mark,t,60,MotionEvent.ACTION_POINTER_UP|256,160);
            assertArrayEquals(beforeLift,mark.values(3));
            mark.resize(9999);
            assertEquals(400,mark.values(3)[3]);
            mark.resize(0);
            assertEquals(20,mark.values(3)[3]);
            Bitmap tall=Bitmap.createBitmap(10,100,Bitmap.Config.ARGB_8888);
            PlacementView portrait=new PlacementView(context,page,points,tall,position);
            assertEquals(60,portrait.values(3)[3]);
            PageView reader=new PageView(context,previews,new File(context.getCacheDir(),"fixture.pdf"),12,page,i->{});
            view[0]=reader;
            draw(reader);
            before[0]=reader.getChildAt(0).getHeight();
            fingers(reader,t,0,0,0);
            fingers(reader,t,20,1,0);
            fingers(reader,t+100,0,0,0);
            fingers(reader,t+100,20,1,0);
            previews.clear();
        });
        SystemClock.sleep(450);
        instrumentation.runOnMainSync(()->{
            draw(view[0]);
            assertTrue("Double tap zoom",view[0].getChildAt(0).getHeight()>before[0]*1.5f);
            previews.clear();
        });
    }

    private static View find(View view,String text) {
        if (view instanceof TextView && ((TextView)view).getText().toString().equals(text)) return view;
        if (view instanceof ViewGroup) {
            ViewGroup group=(ViewGroup)view;
            for(int i=0;i<group.getChildCount();i++) {
                View match=find(group.getChildAt(i),text);
                if (match!=null)return match;
            }
        }
        return null;
    }

    @Test public void scrubberCommitsOnlyOnRelease() {
        instrumentation.runOnMainSync(()->{
            int[] selected={-1};
            float dp=context.getResources().getDisplayMetrics().density;
            PageScrubber rail=new PageScrubber(context,null,2500,new Previews(context),
                    p->selected[0]=p,Color.BLUE,Color.WHITE,Color.BLACK);
            android.widget.FrameLayout host=new android.widget.FrameLayout(context);
            host.addView(rail);
            rail.layout(0,0,720,1600);
            long t=SystemClock.uptimeMillis();
            for(int end:new int[]{MotionEvent.ACTION_CANCEL,MotionEvent.ACTION_UP}) {
                for(int action:new int[]{MotionEvent.ACTION_DOWN,MotionEvent.ACTION_MOVE,end}) {
                    MotionEvent e=MotionEvent.obtain(t,t+20,action,710,
                            action==MotionEvent.ACTION_DOWN?32*dp:1599,0);
                    assertTrue(rail.onTouchEvent(e));
                    e.recycle();
                    assertEquals(action==MotionEvent.ACTION_UP?2499:-1,selected[0]);
                }
            }
        });
    }

    @Test public void swipeAndClearCanBeUndone() {
        android.content.SharedPreferences prefs=context.getSharedPreferences("reading",Context.MODE_PRIVATE);
        String previous=prefs.getString("recent",null);
        ReadingHistory history=new ReadingHistory(context,Runnable::run);
        history.entries.clear();
        for(int i=0;i<2;i++) {
            ReadingHistory.Entry entry=new ReadingHistory.Entry(
                    android.net.Uri.parse("content://dev.rustpdf.debug.fixture/"+i),"sample"+i);
            entry.title="Sample "+i+".pdf";
            entry.total=9;
            entry.page=4;
            history.entries.add(entry);
        }
        history.save();
        MainActivity a=(MainActivity)instrumentation.startActivitySync(
                new Intent(context,MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        try {
            instrumentation.waitForIdleSync();
            View root=a.findViewById(android.R.id.content);
            instrumentation.runOnMainSync(()->{
                View row=find(root,"Sample 0.pdf");
                while(!(row instanceof SwipeRow))row=(View)row.getParent();
                long t=SystemClock.uptimeMillis();
                int[] actions={MotionEvent.ACTION_DOWN,MotionEvent.ACTION_MOVE,MotionEvent.ACTION_UP};
                for(int i=0;i<3;i++) {
                    MotionEvent event=MotionEvent.obtain(t,t+40*i,actions[i],
                            row.getWidth()*(.75f-.30f*i),row.getHeight()/2f,0);
                    row.dispatchTouchEvent(event);
                    event.recycle();
                }
            });
            SystemClock.sleep(350);
            instrumentation.runOnMainSync(()->{
                assertNull(find(root,"Sample 0.pdf"));
                assertNotNull(find(root,"Sample 1.pdf"));
                find(root,"Undo").performClick();
                assertNotNull(find(root,"Sample 0.pdf"));
                find(root,"Clear all").performClick();
                assertNull(find(root,"Recent PDFs"));
                find(root,"Undo").performClick();
                assertNotNull(find(root,"Sample 0.pdf"));
                assertNotNull(find(root,"Sample 1.pdf"));
            });
        } finally {
            instrumentation.runOnMainSync(a::finish);
            instrumentation.waitForIdleSync();
            prefs.edit().putString("recent",previous).apply();
        }
    }

    @Test public void openToolScreens() {
        MainActivity a=(MainActivity)instrumentation.startActivitySync(
                new Intent(context,MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        try {
            instrumentation.runOnMainSync(()->{
                View root=a.findViewById(android.R.id.content);
                find(root,"View all").performClick();
                for(Tool tool:Tool.values()) {
                    View label=find(root,tool.title);
                    assertNotNull(tool.title,label);
                    assertTrue(((View)label.getParent()).performClick());
                    assertNotNull(tool.title,find(root,tool.description));
                    a.getOnBackPressedDispatcher().onBackPressed();
                }
            });
        } finally {instrumentation.runOnMainSync(a::finish);}
    }
}
