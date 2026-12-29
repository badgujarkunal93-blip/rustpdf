package dev.rustpdf;

import android.content.Context;
import android.view.*;
import android.widget.*;
import java.util.function.IntConsumer;

/** Preview discrete tab stops while dragging. Commit only on release. */
final class SlidingTabs extends FrameLayout {
    final View thumb;
    final LinearLayout items;
    private final IntConsumer choose;
    private final int selected,slop;
    private float start,slot;
    private boolean sliding,settling;
    private int preview;

    public SlidingTabs(Context context) {this(context,0,index->{},0);}

    SlidingTabs(Context context,int selected,IntConsumer choose,int inset) {
        super(context);
        this.choose=choose;
        this.selected=selected;
        preview=selected;
        slop=ViewConfiguration.get(context).getScaledTouchSlop();
        setPadding(inset,inset,inset,inset);
        thumb=new View(context);
        items=new LinearLayout(context);
        addView(thumb,0,0);
        addView(items,-1,-2);
    }

    @Override protected void onLayout(boolean changed,int l,int t,int r,int b) {
        super.onLayout(changed,l,t,r,b);
        slot=items.getWidth()/3f;
        thumb.layout(items.getLeft(),items.getTop(),items.getLeft()+Math.round(slot),items.getBottom());
        if(!sliding && !settling)thumb.setTranslationX(visual(selected)*slot);
    }

    private int visual(int index) {return getLayoutDirection()==LAYOUT_DIRECTION_RTL?2-index:index;}

    void select(int index) {
        snap(index,true);
    }

    private void snap(int index,boolean commit) {
        thumb.animate().cancel();
        preview=index;
        float target=visual(index)*slot;
        Runnable finish=()->{
            settling=false;
            if(commit && isAttachedToWindow() && index!=selected) choose.accept(index);
        };
        if(Math.abs(thumb.getTranslationX()-target)<1 || !android.animation.ValueAnimator.areAnimatorsEnabled()) {
            thumb.setTranslationX(target);
            finish.run();
            return;
        }
        settling=true;
        thumb.animate().translationX(target).setDuration(commit?85:65)
                .setInterpolator(new android.view.animation.DecelerateInterpolator(1.5f))
                .withEndAction(finish).start();
    }

    private void track(float x) {
        // Cross slightly past the midpoint to avoid chatter near a boundary.
        float position=(x-items.getLeft())/slot-.5f;
        if(Math.abs(position-visual(preview))<.56f)return;
        int index=visual(Math.max(0,Math.min(2,Math.round(position))));
        if(index==preview)return;
        performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
        snap(index,false);
    }

    @Override public boolean onInterceptTouchEvent(MotionEvent event) {
        if(event.getActionMasked()==MotionEvent.ACTION_DOWN) {
            if(settling) snap(selected,false);
            start=event.getX();
            sliding=false;
        }
        if(event.getActionMasked()==MotionEvent.ACTION_MOVE && Math.abs(event.getX()-start)>slop) {
            sliding=true;
            if(slot>0)track(event.getX());
            return true;
        }
        return false;
    }

    @Override public boolean performClick() {
        super.performClick();
        return items.getChildCount()>selected && items.getChildAt(selected).performClick();
    }

    @Override public boolean onTouchEvent(MotionEvent event) {
        if(slot<=0)return false;
        float x=Math.max(0,Math.min(2*slot,event.getX()-items.getLeft()-slot/2));
        switch(event.getActionMasked()) {
            case MotionEvent.ACTION_MOVE -> {
                if(Math.abs(event.getX()-start)>slop)sliding=true;
                if(sliding)track(event.getX());
            }
            case MotionEvent.ACTION_UP,MotionEvent.ACTION_CANCEL -> {
                if(sliding && event.getActionMasked()==MotionEvent.ACTION_UP)track(event.getX());
                int index=sliding?preview:visual(Math.round(x/slot));
                if(!sliding && index==selected && event.getActionMasked()==MotionEvent.ACTION_UP)return performClick();
                sliding=false;
                select(event.getActionMasked()==MotionEvent.ACTION_CANCEL?selected:index);
            }
        }
        return true;
    }
}
