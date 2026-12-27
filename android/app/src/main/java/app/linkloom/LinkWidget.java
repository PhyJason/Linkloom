package app.linkloom;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.widget.RemoteViews;

/** No filenames, device names, codes or clipboard content on a public surface. */
public final class LinkWidget extends AppWidgetProvider {
    private static volatile String status="轻触打开";

    static PendingIntent open(Context context) {
        Intent launch=new Intent(context, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(context,10,launch,
                PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private static RemoteViews view(Context context) {
        RemoteViews rv=new RemoteViews(context.getPackageName(),R.layout.widget);
        rv.setTextViewText(R.id.widget_status,status);
        rv.setOnClickPendingIntent(R.id.widget_root,open(context));
        return rv;
    }

    @Override public void onUpdate(Context context,AppWidgetManager manager,int[] ids) {
        manager.updateAppWidget(ids,view(context));
    }

    static void update(Context context,String value){
        status=value;
        AppWidgetManager mgr=AppWidgetManager.getInstance(context);
        if(mgr!=null)mgr.updateAppWidget(new ComponentName(context,LinkWidget.class),view(context));
    }
}
