package app.linkloom;

/** Geometry for the local viewport. It never sends input or changes the host's mode. */
final class RemoteViewport {
    private int viewW,viewH,sourceW,sourceH;
    private float baseW,baseH,zoom=1f;
    private boolean nativeMode;
    float left, top, width, height;

    void fit(int vw,int vh,int frameW,int frameH){
        viewW=vw;viewH=vh;sourceW=frameW;sourceH=frameH;
        float scale=vw>0&&vh>0&&frameW>0&&frameH>0
                ?Math.min(vw/(float)frameW,vh/(float)frameH):0f;
        baseW=frameW*scale;baseH=frameH*scale;
        reset();
    }

    void reset(){
        nativeMode=false;zoom=1f;width=baseW;height=baseH;
        left=(viewW-width)/2f;top=(viewH-height)/2f;
    }

    boolean empty(){return width<=0||height<=0;}
    boolean zoomed(){return width>viewW+0.5f||height>viewH+0.5f;}
    boolean contains(float x,float y){
        return !empty()&&x>=left&&x<left+width&&y>=top&&y<top+height;
    }

    void transform(float oldX,float oldY,float newX,float newY,float factor){
        if(empty()||!Float.isFinite(factor)||factor<=0f)return;
        float u=(oldX-left)/width,v=(oldY-top)/height;
        float nativeZoom=nativeMode?sourceW/baseW:1f;
        zoom=Math.max(Math.min(1f,nativeZoom),Math.min(Math.max(4f,nativeZoom),zoom*factor));
        width=baseW*zoom;height=baseH*zoom;
        left=place(viewW,width,newX-u*width);
        top=place(viewH,height,newY-v*height);
    }
    void nativePixels(){
        if(empty())return;
        nativeMode=true;zoom=sourceW/baseW;
        width=sourceW;height=sourceH;
        left=(viewW-width)/2f;top=(viewH-height)/2f;
    }
    private static float place(int window,float image,float wanted){
        return image<=window?(window-image)/2f:Math.max(window-image,Math.min(0f,wanted));
    }

    int pointX(float x){return normal((x-left)/width);}
    int pointY(float y){return normal((y-top)/height);}
    static int normal(float value){
        return Math.round(Math.min(1f,Math.max(0f,value))*65535f);
    }
}
