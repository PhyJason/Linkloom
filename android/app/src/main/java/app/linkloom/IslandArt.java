package app.linkloom;

import android.content.Context;
import android.graphics.*;
import android.view.View;

/** Local vector artwork. No web requests, fonts or bitmap resources. */
final class IslandArt extends View {
    static final int BRAND = 0, PAIR = 1, FILES = 2, REMOTE = 3;
    private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final int kind;
    private final Palette palette;

    IslandArt(Context context, int kind, Palette palette) {
        super(context);
        this.kind = kind;
        this.palette=palette;
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    private void box(Canvas c, float x, float y, float w, float h, float r, int color) {
        p.setStyle(Paint.Style.FILL); p.setColor(color);
        c.drawRoundRect(x, y, x + w, y + h, r, r, p);
    }

    private void line(Canvas c, int color, float width, float... points) {
        p.setStyle(Paint.Style.STROKE); p.setColor(color);
        p.setStrokeWidth(width); p.setStrokeCap(Paint.Cap.ROUND); p.setStrokeJoin(Paint.Join.ROUND);
        Path path = new Path();
        path.moveTo(points[0], points[1]);
        for (int i = 2; i < points.length; i += 2) path.lineTo(points[i], points[i + 1]);
        c.drawPath(path, p);
    }

    @Override protected void onDraw(Canvas c) {
        float scale = Math.min(getWidth()/160f, getHeight()/116f);
        c.translate((getWidth()-160*scale)/2f,(getHeight()-116*scale)/2f);
        c.scale(scale,scale);
        final int teal=palette.dark?palette.soft:palette.accent, dark=palette.dark?palette.art:palette.ink,
                white=0xffffffff, sea=palette.art, gold=0xfff7b94d;
        if(kind==BRAND) {
            box(c,22,0,116,116,34,teal);
            c.rotate(-38,80,58);
            for(int x:new int[]{32,70}) {
                p.setStyle(Paint.Style.STROKE); p.setColor(x==32?white:palette.art);
                p.setStrokeWidth(10); c.drawRoundRect(x,37,x+58,79,20,20,p);
            }
            return;
        }
        p.setStyle(Paint.Style.FILL);p.setColor((palette.art&0xffffff)|0x20000000);
        c.drawOval(12,83,146,109,p);
        p.setColor((palette.art&0xffffff)|0x44000000);
        c.drawCircle(83,54,50,p);
        c.drawCircle(20,31,4,p);
        line(c,gold,2.7f,138,16,138,28);
        line(c,gold,2.7f,132,22,144,22);
        if(kind==FILES){
            box(c,27,30,99,62,8,teal);
            box(c,27,23,36,22,7,teal);
            c.save(); c.rotate(15,98,49);
            box(c,76,12,42,59,5,gold); c.restore();
            c.save(); c.rotate(-7,70,48);
            box(c,48,15,47,60,5,white);
            for(int y=25;y<45;y+=8) line(c,0xffa1cfc8,2,56,y,84,y);
            c.restore();
            box(c,30,48,104,47,8,sea);
            line(c,white,3,81,83,81,60); line(c,white,3,73,68,81,60,89,68);
        } else {
            box(c,65,71,18,16,3,teal);
            box(c,47,86,54,5,2,teal);
            box(c,15,18,118,59,8,dark);
            box(c,20,23,108,48,4,white);
            box(c,24,27,100,40,3,palette.dark?0xffe7eefb:palette.soft);
            if(kind==PAIR) {
                line(c,teal,3,40,41,78,41,71,34);
                line(c,teal,3,81,53,43,53,50,60);
            } else {
                Path pointer=new Path();
                pointer.moveTo(52,32);pointer.lineTo(81,47);pointer.lineTo(67,50);
                pointer.lineTo(61,62);pointer.close();
                p.setColor(teal); c.drawPath(pointer,p);
            }
            c.save(); c.rotate(7,121,72);
            box(c,101,40,40,62,8,teal);
            box(c,104,43,34,56,6,white);
            box(c,115,46,12,2,1,teal);
            box(c,108,53,26,33,4,sea);
            if(kind==PAIR) line(c,white,2.5f,114,69,119,74,129,63);
            else box(c,109,87,24,7,3,gold);
            c.restore();
        }
    }
}
