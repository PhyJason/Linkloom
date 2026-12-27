package app.linkloom;

import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import javax.imageio.ImageIO;

/** Synthetic Android host cache test, using the desktop JVM's JPEG encoder. */
public final class PerfAndroidHost {
    private static volatile int sink;

    private static ByteBuffer pixels(int w,int h,int pad,int offset,int background){
        int row=w*4, stride=row+pad;
        ByteBuffer b=ByteBuffer.allocateDirect(offset+(h-1)*stride+row);
        for(int y=0;y<h;y++){
            int head=offset+y*stride;
            for(int x=0;x<w;x++)
                b.putInt(head+x*4, (background+x/20)<<24|(y/8)<<16|0x2740);
            // No padding is mapped for the final row.
            if(y+1<h)for(int p=0;p<pad;p++)b.put(head+row+p,(byte)p);
        }
        b.position(offset);
        return b;
    }

    private static void ensure(boolean ok){
        if(!ok)throw new AssertionError("RGBA cache regression");
    }

    private static void test(){
        int w=37,h=13,pad=92,offset=7,row=w*4,stride=row+pad;
        var reference=pixels(w,h,pad,offset,0);
        var source=pixels(w,h,pad,offset,0);
        var cache=new PhoneHost.Pixels();
        var packed=cache.prepare(reference,w,h,stride);
        ensure(packed.remaining()==row*h);
        for(int y=0;y<h;y++)
            for(int x=0;x<row;x++)
                ensure(packed.get(row*y+x)==reference.get(offset+stride*y+x));
        ensure(reference.position()==offset);
        source.put(offset+row+8,(byte)0x67);
        ensure(cache.prepare(source,w,h,stride)==null); // padding is not a pixel
        int last=source.limit()-1;
        source.put(last,(byte)(source.get(last)^1));
        ensure(cache.prepare(source,w,h,stride)!=null); // change at very last byte
        ensure(cache.prepare(source,w,h,stride)==null);
        var partial=source.duplicate();partial.limit(partial.limit()-1);
        try{cache.prepare(partial,w,h,stride);throw new AssertionError("partial row accepted");}
        catch(IllegalArgumentException expected){/* no final padding, but all pixels required */}

        var still=pixels(w,h,0,offset,0);
        ensure(new PhoneHost.Pixels().prepare(still,w,h,row).remaining()==w*h*4);
        for(int i=0;i<40;i++){
            // Exact edits must not be lost through cache or cooldown.
            still.put(still.limit()-1,(byte)i);
            ensure(cache.prepare(still,w,h,row)!=null);
        }
        boolean hit=false;
        for(int i=0;i<15;i++)if(cache.prepare(still,w,h,row)==null)hit=true;
        ensure(hit); // caching resumes after cooldown
        ensure(new PhoneHost.Pixels().prepare(still,w,h,row)!=null); // new session
    }

    private static long bench(boolean reuse,int n) throws Exception {
        int w=960,h=540,row=w*4,pad=64;
        ByteBuffer src=pixels(w,h,pad,0,5);
        ByteBuffer other=pixels(w,h,pad,0,5);
        var image=new BufferedImage(w,h,BufferedImage.TYPE_INT_RGB);
        var out=new ByteArrayOutputStream();
        var scratch=new int[w];
        var cache=new PhoneHost.Pixels();
        var tight=ByteBuffer.allocateDirect(row*h);
        int encoded=0;
        long start=System.nanoTime();
        for(int i=0;i<n;i++){
            ByteBuffer current=i%2==0?src:other;
            ByteBuffer rgba;
            if(reuse){
                rgba=cache.prepare(current,w,h,row+pad);
                if(rgba==null)continue;
            }else{
                // Old path normalizes every padded frame before encoding.
                tight.clear();
                for(int y=0;y<h;y++){
                    int p=y*(row+pad);
                    current.limit(p+row).position(p);
                    tight.put(current);
                }
                current.clear();
                rgba=tight.flip();
            }
            for(int y=0;y<h;y++){
                for(int x=0;x<w;x++)scratch[x]=rgba.getInt(y*row+x*4)>>>8;
                image.setRGB(0,y,w,1,scratch,0,w);
            }
            out.reset();
            ensure(ImageIO.write(image,"jpeg",out));
            sink=out.size();
            encoded++;
        }
        ensure(encoded==(reuse?1:n));
        return System.nanoTime()-start;
    }

    public static void main(String[] args) throws Exception {
        test();
        for(int i=0;i<2;i++){bench(false,24);bench(true,24);}
        int n=160;
        long old=bench(false,n), next=bench(true,n);
        System.out.printf(java.util.Locale.ROOT,
                "RGBA cases passed; %d old encodes versus 1 cached, %.2f -> %.2f ms, %.2fx%n",
                n,old/1e6,next/1e6,(double)old/next);
    }
}
