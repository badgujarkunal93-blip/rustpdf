package dev.rustpdf;

import android.content.Context;
import android.view.*;
import android.widget.FrameLayout;

/** Leave taps to the row and vertical gestures to its ScrollView. */
final class SwipeRow extends FrameLayout {
    private final int slop;
    private float startX,startY;
    private boolean dragging,dismissing;

    public SwipeRow(Context context) {
        super(context);
        slop=ViewConfiguration.get(context).getScaledTouchSlop();
    }

    @Override public boolean onInterceptTouchEvent(MotionEvent event) {
        if(dismissing)return true;
        switch(event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN -> {
                startX=event.getX();
                startY=event.getY();
                dragging=false;
            }
            case MotionEvent.ACTION_MOVE -> {
                float dx=event.getX()-startX;
                if(Math.abs(dx)>slop && Math.abs(dx)>1.4f*Math.abs(event.getY()-startY)) {
                    dragging=true;
                    getParent().requestDisallowInterceptTouchEvent(true);
                    move(dx);
                    return true;
                }
            }
        }
        return false;
    }

    private void move(float dx) {
        View card=getChildAt(0);
        card.animate().cancel();
        card.setTranslationX(dx);
        card.setAlpha(Math.max(.25f,1-Math.abs(dx)/Math.max(1,getWidth())));
    }

    @Override public boolean performClick() {
        return super.performClick();
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        if(!dragging)return dismissing;
        float dx=e.getX()-startX;
        View card=getChildAt(0);
        switch(e.getActionMasked()) {
            case MotionEvent.ACTION_MOVE -> move(dx);
            case MotionEvent.ACTION_UP,MotionEvent.ACTION_CANCEL,MotionEvent.ACTION_POINTER_DOWN -> {
                dragging=false;
                dismissing=e.getActionMasked()==MotionEvent.ACTION_UP && Math.abs(dx)>=getWidth()*.32f;
                card.animate().translationX(dismissing?Math.copySign(getWidth(),dx):0)
                        .alpha(dismissing?0:1).setDuration(145).withEndAction(()->{
                            if(dismissing && isAttachedToWindow())performClick();
                        }).start();
            }
        }
        return true;
    }
}
