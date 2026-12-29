package app.linkloom;

final class RemoteViewportTest {
    private static void eq(int expect,int actual,int tolerance){
        if(Math.abs(expect-actual)>tolerance)
            throw new AssertionError("expected "+expect+", got "+actual);
    }
    private static void check(boolean ok){if(!ok)throw new AssertionError();}
    public static void main(String[] args){
        RemoteViewport v=new RemoteViewport();
        v.fit(360,720,1280,720);
        check(v.contains(180,360)&&!v.contains(180,10));
        eq(32768,v.pointX(180),1);eq(32768,v.pointY(360),1);
        int anchor=v.pointX(230);
        v.transform(230,360,230,360,2);
        check(v.zoomed());eq(anchor,v.pointX(230),1);
        v.transform(230,360,180,360,1);
        eq(anchor,v.pointX(180),1);
        v.transform(180,360,999,360,1);
        eq(0,v.pointX(0),1);
        v.transform(180,360,-999,360,1);
        eq(65535,v.pointX(360),1);
        v.transform(180,360,180,360,100);
        eq(1440,Math.round(v.width),0);
        v.reset();check(!v.zoomed());
        v.fit(720,360,720,1280);
        check(v.contains(360,180)&&!v.contains(12,180));
        eq(0,v.pointY(0),0);eq(65535,v.pointY(360),0);
        v.fit(360,720,1280,720);v.nativePixels();
        check(v.zoomed());eq(1280,Math.round(v.width),0);eq(720,Math.round(v.height),0);
        eq(32768,v.pointX(180),1);eq(32768,v.pointY(360),1);
        v.transform(180,360,9999,360,1);
        eq(0,v.pointX(0),0);
        v.fit(720,360,320,200);v.nativePixels();
        check(!v.zoomed());eq(320,Math.round(v.width),0);eq(200,Math.round(v.left),0);
        v.reset();eq(576,Math.round(v.width),0);
        v.fit(0,0,0,0);v.nativePixels();check(v.empty()&&!v.contains(0,0));
        System.out.println("RemoteViewport: fit, anchor, pan, clamp, zoom limit, 1:1 and rotation passed");
    }
}
