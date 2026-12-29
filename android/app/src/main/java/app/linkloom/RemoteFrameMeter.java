package app.linkloom;

/** Counts locally decoded images, not socket traffic or end-to-end latency. */
final class RemoteFrameMeter {
    static final class Sample {
        final float fps,kib;
        Sample(float fps,float kib){this.fps=fps;this.kib=kib;}
    }

    private long since=-1,bytes;
    private int frames;

    void reset(){since=-1;frames=0;bytes=0;}

    Sample observe(long now,int jpegBytes){
        if(since<0||now<since){reset();since=now;return null;}
        if(jpegBytes>0){frames++;bytes+=jpegBytes;}
        long elapsed=now-since;
        if(elapsed<1000)return null;
        Sample result=new Sample(frames*1000f/elapsed,bytes*1000f/(1024f*elapsed));
        reset();since=now;
        return result;
    }
}
