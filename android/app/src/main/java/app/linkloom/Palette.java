package app.linkloom;

import android.graphics.Color;

/** Application palettes: surface, contrasting text, accent pair and artwork. */
final class Palette {
    static final Palette[] ALL={
        new Palette("潮汐",false,0xfff2f8f7,0xffffffff,0xff12383c,0xff516f77,
                0xff00796b,0xffdbf5eb,0xffdcebe8,0xff43bda8),
        new Palette("海盐",false,0xfff2f6fc,0xffffffff,0xff172f51,0xff536780,
                0xff285cbb,0xffe2edff,0xffdce5f3,0xff59a6e9),
        new Palette("紫藤",false,0xfff7f4fc,0xfffffeff,0xff302644,0xff695e7d,
                0xff6a46a9,0xffefe6ff,0xffe7e0f2,0xffa484de),
        new Palette("落日",false,0xfffff6f0,0xfffffefd,0xff482c27,0xff806059,
                0xffaa412b,0xffffe4d8,0xfff1ded3,0xffec8766),
        new Palette("深潜",true,0xff0e1b22,0xff172b34,0xfff2fafb,0xffaec2cd,
                0xff65e0bc,0xff1e433f,0xff2b434d,0xff47bda4),
        new Palette("星云",true,0xff141524,0xff202136,0xfff2f0fe,0xffbab9d1,
                0xffc8b1ff,0xff393054,0xff353651,0xffaa87ea)
    };
    final String name;
    final boolean dark;
    final int bg,surface,ink,sub,accent,soft,edge,art;
    Palette(String name,boolean dark,int bg,int surface,int ink,int sub,
            int accent,int soft,int edge,int art){
        this.name=name;this.dark=dark;this.bg=bg;this.surface=surface;
        this.ink=ink;this.sub=sub;this.accent=accent;this.soft=soft;
        this.edge=edge;this.art=art;
    }
    int onAccent(){return dark?bg:Color.WHITE;}
}
