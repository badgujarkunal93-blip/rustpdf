package dev.rustpdf;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.graphics.*;
import android.graphics.drawable.Drawable;
import android.view.View;
import android.view.animation.LinearInterpolator;

/** Holds the old palette still while the new one spreads from the mode button. */
final class ThemeSplash extends Drawable {
    private static final int STEPS = 384;
    private static final float[] dx = new float[STEPS], dy = new float[STEPS], lobe = new float[STEPS];
    static {
        // Match the desktop paint edge in src/app/shell.rs.
        for (int i=0; i<STEPS; i++) {
            double a = 2*Math.PI*i/STEPS;
            dx[i]=(float)Math.cos(a);
            dy[i]=(float)Math.sin(a);
            lobe[i]=(float)(.07*Math.sin(9*a)+.045*Math.cos(17*a)+.025*Math.sin(31*a));
        }
    }

    private final Path edge = new Path();
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float x, y, distance;
    private final ValueAnimator animator = ValueAnimator.ofFloat(0,1);
    private float progress;

    static ThemeSplash capture(View root, View button) {
        int w=root.getWidth(), h=root.getHeight();
        if (!ValueAnimator.areAnimatorsEnabled() || w<=0 || h<=0 || (long)w*h>6000000) return null;
        int[] origin=new int[2], offset=new int[2];
        button.getLocationInWindow(origin);
        root.getLocationInWindow(offset);
        try {
            Bitmap frame=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
            button.jumpDrawablesToCurrentState();
            root.draw(new Canvas(frame));
            return new ThemeSplash(frame,origin[0]-offset[0]+button.getWidth()/2f,
                    origin[1]-offset[1]+button.getHeight()/2f);
        } catch (OutOfMemoryError | IllegalArgumentException unavailable) {
            return null;
        }
    }

    private ThemeSplash(Bitmap frame,float x,float y) {
        this.x=x;
        this.y=y;
        int w=frame.getWidth(), h=frame.getHeight();
        distance=(float)Math.hypot(Math.max(x,w-x),Math.max(y,h-y));
        setBounds(0,0,w,h);
        paint.setShader(new BitmapShader(frame,Shader.TileMode.CLAMP,Shader.TileMode.CLAMP));
    }

    void start(View root,Runnable finished) {
        root.getOverlay().add(this);
        animator.setDuration(2100);
        animator.setInterpolator(new LinearInterpolator());
        animator.addUpdateListener(a -> {
            progress=a.getAnimatedFraction();
            invalidateSelf();
        });
        animator.addListener(new AnimatorListenerAdapter() {
            @Override public void onAnimationEnd(Animator a) {
                root.getOverlay().remove(ThemeSplash.this);
                finished.run();
            }
        });
        animator.start();
    }

    void cancel() { animator.cancel(); }

    @Override public void draw(Canvas canvas) {
        float t=progress;
        float radius=distance*t*(.6f+.4f*t*(3-2*t));
        edge.rewind();
        edge.setFillType(Path.FillType.EVEN_ODD);
        edge.addRect(0,0,getBounds().width(),getBounds().height(),Path.Direction.CW);
        for (int i=0; i<STEPS; i++) {
            float r=radius*(1+lobe[i]*(1-t*t));
            float px=x+r*dx[i], py=y+r*dy[i];
            if (i==0) edge.moveTo(px,py); else edge.lineTo(px,py);
        }
        edge.close();
        canvas.drawPath(edge,paint);
    }

    @Override public void setAlpha(int alpha) { paint.setAlpha(alpha); invalidateSelf(); }
    @Override public void setColorFilter(ColorFilter filter) { paint.setColorFilter(filter); invalidateSelf(); }
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
}
