package app.linkloom;

final class RemoteFrameMeterTest {
    private static void check(boolean value){
        if(!value)throw new AssertionError("Unexpected viewer meter sample");
    }
    public static void main(String[] args){
        RemoteFrameMeter meter=new RemoteFrameMeter();
        check(meter.observe(100,500)==null); // establishes the measurement window
        check(meter.observe(500,1024)==null);
        check(meter.observe(800,1024)==null);
        RemoteFrameMeter.Sample sample=meter.observe(1100,0);
        check(sample.fps==2f&&sample.kib==2f&&sample.gap95==400);
        sample=meter.observe(2500,0); // cursor heartbeat, not a new JPEG
        check(sample.fps==0f&&sample.kib==0f&&sample.gap95==-1);
        check(meter.observe(2600,1024)==null);
        sample=meter.observe(3500,0);
        check(sample.gap95==1800); // retain the preceding decoded frame across statistics windows
        meter.reset();
        check(meter.observe(1,999)==null);
        sample=meter.observe(2001,4096);
        check(sample.fps==.5f&&sample.kib==2f);
        System.out.println("RemoteFrameMeter: decoded samples, intervals, zero-byte pulses and reset passed");
    }
}
