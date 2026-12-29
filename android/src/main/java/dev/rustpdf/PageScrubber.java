package dev.rustpdf;

import android.content.Context;
import android.graphics.*;
import android.view.*;
import java.io.File;
import java.util.function.IntConsumer;

/** Keep the reader stationary until the user commits a page. */
final class PageScrubber extends View {
    private final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final RectF box=new RectF();
    private final float dp;
    private final int total,accent,card,ink;
    private final File file;
    private final Previews previews;
    private final IntConsumer jump;
    private int current,target;
    private boolean dragging, moved, queued;
    private Bitmap thumbnail;
    private float offset;
    private String caption;

    public PageScrubber(Context context) {
        this(context,null,2,new Previews(context),p->{},Color.BLUE,Color.WHITE,Color.BLACK);
    }

    PageScrubber(Context context,File file,int total,Previews previews,IntConsumer jump,int accent,int card,int ink) {
        super(context);
        this.file=file;
        this.total=total;
        this.previews=previews;
        this.jump=jump;
        this.accent=accent;
        this.card=card;
        this.ink=ink;
        dp=getResources().getDisplayMetrics().density;
        paint.setTypeface(Typeface.DEFAULT_BOLD);
        paint.setTextAlign(Paint.Align.CENTER);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO); // Accessible Go to page is in the toolbar.
    }

    void page(int page) { current=page; invalidate(); }
    private float span() {return Math.max(1,getHeight()-64*dp);}
    private float center() {return 32*dp+span()*(dragging?target:current)/(total-1);}
    private final Runnable request=()->loadPreview();

    private void loadPreview() {
        queued=false;
        if(file==null)return;
        int requested=target;
        previews.load(this,file,requested,Math.round(112*dp),(image,count,error)->{
            if(requested!=target || !dragging)return;
            thumbnail=image;
            invalidate();
        });
    }

    private void select(int index) {
        target=index;
        caption=(index+1)+" / "+total;
        thumbnail=null;
        if(!queued) {
            queued=true;
            postDelayed(request,48);
        }
        invalidate();
    }

    private void reset() {
        queued=false;
        dragging=false;
        thumbnail=null;
        removeCallbacks(request);
        previews.cancel(this);
        invalidate();
    }

    @Override protected void onDetachedFromWindow() {
        reset();
        super.onDetachedFromWindow();
    }

    @Override public boolean performClick() {
        return super.performClick();
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        switch(e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN -> {
                if(e.getX()<getWidth()-48*dp || Math.abs(e.getY()-center())>26*dp)return false;
                offset=e.getY()-center();
                dragging=true;
                moved=false;
                select(current);
                getParent().requestDisallowInterceptTouchEvent(true);
            }
            case MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP -> {
                if(!dragging)return false;
                int index=Math.round((e.getY()-offset-32*dp)/span()*(total-1));
                index=Math.max(0,Math.min(total-1,index));
                if(Math.abs(e.getY()-offset-(32*dp+span()*current/(total-1)))>
                        ViewConfiguration.get(getContext()).getScaledTouchSlop())moved=true;
                if(moved && index!=target)select(index);
                if(e.getActionMasked()==MotionEvent.ACTION_UP) {
                    reset();
                    if(moved)jump.accept(index);
                    else performClick();
                }
            }
            case MotionEvent.ACTION_CANCEL, MotionEvent.ACTION_POINTER_DOWN -> reset();
        }
        return true;
    }

    @Override protected void onDraw(Canvas c) {
        float x=getWidth()-19*dp,y=center();
        paint.setColor(accent);
        paint.setAlpha(dragging?255:215);
        c.drawRoundRect(x-13*dp,y-21*dp,x+13*dp,y+21*dp,13*dp,13*dp,paint);
        paint.setColor(Color.WHITE);
        for(int i=-1;i<=1;i++) c.drawRoundRect(x-6*dp,y+(4*i-1)*dp,x+6*dp,y+(4*i+1)*dp,dp,dp,paint);
        if(!dragging)return;
        float h=Math.min(182*dp,getHeight()-8*dp);
        float top=Math.max(4*dp,Math.min(y-h/2,getHeight()-h-4*dp));
        float right=getWidth()-52*dp,left=right-128*dp;
        paint.setColor(accent);
        c.drawRoundRect(left-dp,top-dp,right+dp,top+h+dp,13*dp,13*dp,paint);
        paint.setColor(card);
        c.drawRoundRect(left,top,right,top+h,12*dp,12*dp,paint);
        if(thumbnail!=null && h>48*dp) {
            float scale=Math.min(112*dp/thumbnail.getWidth(),(h-40*dp)/thumbnail.getHeight());
            float cx=(left+right)/2,cy=top+(h-28*dp)/2;
            float w=scale*thumbnail.getWidth()/2,b=scale*thumbnail.getHeight()/2;
            box.set(cx-w,cy-b,cx+w,cy+b);
            c.drawBitmap(thumbnail,null,box,paint);
        }
        paint.setTextSize(13*dp);
        paint.setColor(ink);
        c.drawText(caption,(left+right)/2,top+h-11*dp,paint);
    }
}
