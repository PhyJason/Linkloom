package app.linkloom;

import javax.imageio.ImageIO;
import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.util.Random;

// Desktop JVM test/benchmark only. No Android UI, real imagery or network use.
public final class PerfAndroidStill {
    private static volatile int sink;
    private static byte[] jpg(int seed) throws Exception {
        BufferedImage img=new BufferedImage(960,540,BufferedImage.TYPE_INT_RGB);
        Random rng=new Random(seed);
        for(int y=0;y<540;y++)for(int x=0;x<960;x++)
            img.setRGB(x,y,((x/24*13)&255)<<16|((y/30*21)&255)<<8|rng.nextInt(40));
        ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        bytes.write(new byte[4]);
        if(!ImageIO.write(img,"jpeg",bytes))throw new AssertionError("no JPEG encoder");
        return bytes.toByteArray();
    }
    private static BufferedImage decode(byte[] payload) throws Exception {
        return ImageIO.read(new ByteArrayInputStream(payload,4,payload.length-4));
    }
    private static long run(boolean reuse,byte[][] frames,int repeats,int expected) throws Exception {
        long start=System.nanoTime();
        int decodes=0;
        byte[] displayed=null;
        BufferedImage image=null;
        for(int i=0;i<repeats;i++){
            byte[] next=frames[i%frames.length];
            if(!reuse||!DesktopSurface.sameJpeg(next,displayed)){
                image=decode(next);
                displayed=next;
                decodes++;
            }
            sink=image.getRGB(i%960,i%540)+(next[0]&255);
        }
        if(decodes!=expected)throw new AssertionError("unexpected decode count "+decodes);
        return System.nanoTime()-start;
    }
    public static void main(String[] args) throws Exception {
        byte[] original=jpg(1);
        byte[] changed=jpg(2);
        byte[] cursor=original.clone();cursor[0]=33;cursor[3]=44;
        byte[] mutation=original.clone();mutation[mutation.length-3]^=1;
        if(!DesktopSurface.sameJpeg(original,cursor)||DesktopSurface.sameJpeg(original,changed)
                ||DesktopSurface.sameJpeg(original,mutation)||DesktopSurface.sameJpeg(original,null)
                ||DesktopSurface.sameJpeg(null,original)||DesktopSurface.sameJpeg(new byte[4],new byte[4]))
            throw new AssertionError("frame comparison");
        byte[][] still={original,cursor};
        byte[][] dynamic={original,changed};
        for(int k=0;k<3;k++){run(false,still,36,36);run(true,still,120,1);}
        int n=210;
        long b=run(false,still,n,n);
        long o=run(true,still,n,1);
        long d=run(true,dynamic,30,30);
        System.out.printf(java.util.Locale.ROOT,
                "synthetic still: %d JPEG bytes; old %d decodes, %.2f ms; cached 1 decode, %.2f ms; %.1fx; alternating 30/30 decoded in %.2f ms%n",
                original.length-4,n,b/1e6,o/1e6,(double)b/o,d/1e6);
    }
}
