package io.github.jade_on_mesh.starscreen;

import android.content.Context;
import android.graphics.PixelFormat;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;

/** Shows the panel's frame, scaled to fit with its own aspect ratio, and passes touches to it. */
public final class PanelView extends SurfaceView implements SurfaceHolder.Callback {
    private final int pw, ph;

    public PanelView(Context c, int panelWidth, int panelHeight) {
        super(c);
        pw = panelWidth;
        ph = panelHeight;
        getHolder().setFormat(PixelFormat.RGB_565);
        getHolder().addCallback(this);
        setKeepScreenOn(true);
    }

    @Override protected void onMeasure(int wSpec, int hSpec) {
        int w = View.MeasureSpec.getSize(wSpec), h = View.MeasureSpec.getSize(hSpec);
        if (w * ph > h * pw) w = h * pw / ph; else h = w * ph / pw;
        setMeasuredDimension(w, h);
    }

    @Override public void surfaceCreated(SurfaceHolder h) { Native.setSurface(h.getSurface()); }
    @Override public void surfaceChanged(SurfaceHolder h, int f, int w, int hh) { Native.setSurface(h.getSurface()); }
    @Override public void surfaceDestroyed(SurfaceHolder h) { Native.setSurface(null); }

    @Override public boolean onTouchEvent(MotionEvent e) {
        if (getWidth() == 0 || getHeight() == 0) return false;
        int x = (int) (e.getX(0) * pw / getWidth()), y = (int) (e.getY(0) * ph / getHeight());
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_MOVE:
                Native.touch(x, y, true);
                return true;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                Native.touch(x, y, false);
                performClick();
                return true;
            default:
                return true;
        }
    }

    @Override public boolean performClick() { return super.performClick(); }
}
