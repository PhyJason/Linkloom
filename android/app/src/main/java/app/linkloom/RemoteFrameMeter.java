package app.linkloom;

/** Counts locally decoded images, not socket traffic or end-to-end latency. */
final class RemoteFrameMeter {
    static final class Sample {
        final float fps,kib;
        final long gap95;
        Sample(float fps,float kib,long gap95){this.fps=fps;this.kib=kib;this.gap95=gap95;}
    }

    private long since=-1,bytes,lastDecoded=-1;
    private int frames,gapCount;
    private final long[] gaps=new long[256];

    void reset(){since=lastDecoded=-1;frames=gapCount=0;bytes=0;}

    Sample observe(long now,int jpegBytes){
        if(since<0||now<since||now<lastDecoded){reset();since=now;if(jpegBytes>0)lastDecoded=now;return null;}
        if(jpegBytes>0){
            frames++;bytes+=jpegBytes;
            if(lastDecoded>=0&&gapCount<gaps.length)gaps[gapCount++]=now-lastDecoded;
            lastDecoded=now;
        }
        long elapsed=now-since;
        if(elapsed<1000)return null;
        java.util.Arrays.sort(gaps,0,gapCount);
        long gap95=gapCount==0?-1:gaps[(gapCount*95+99)/100-1];
        Sample result=new Sample(frames*1000f/elapsed,bytes*1000f/(1024f*elapsed),gap95);
        since=now;frames=gapCount=0;bytes=0;
        return result;
    }
}
