package dev.rustpdf;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.*;
import java.util.concurrent.TimeUnit;

/** One local reminder, only when explicitly requested. No device registration. */
public final class StarReminder extends BroadcastReceiver {
    private static final String CHANNEL="github_support";
    private static final int ID=604;
    private static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("appearance",Context.MODE_PRIVATE);
    }

    static void recordUse(SharedPreferences p) {
        int uses=p.getInt("support_uses",0);
        if(uses<3 && !p.getBoolean("support_seen",false))
            p.edit().putInt("support_uses",uses+1).apply();
    }

    static boolean due(SharedPreferences p) {
        return p.getInt("support_uses",0)>=3 && !p.getBoolean("support_seen",false);
    }

    static Intent repository() {
        return new Intent(Intent.ACTION_VIEW,Uri.parse("https://github.com/badgujarkunal93-blip/rustpdf"));
    }

    private static PendingIntent alarm(Context c) {
        return PendingIntent.getBroadcast(c,ID,new Intent(c,StarReminder.class),PendingIntent.FLAG_IMMUTABLE);
    }

    static void dismiss(Context c) {
        prefs(c).edit().putBoolean("support_seen",true).remove("support_pending").apply();
        c.getSystemService(AlarmManager.class).cancel(alarm(c));
        c.getSystemService(NotificationManager.class).cancel(ID);
    }

    static boolean schedule(Context c) {
        NotificationManager manager=c.getSystemService(NotificationManager.class);
        if(!manager.areNotificationsEnabled())return false;
        manager.createNotificationChannel(new NotificationChannel(CHANNEL,"GitHub reminder",NotificationManager.IMPORTANCE_LOW));
        if(manager.getNotificationChannel(CHANNEL).getImportance()==NotificationManager.IMPORTANCE_NONE)return false;
        prefs(c).edit().putBoolean("support_pending",true).apply();
        c.getSystemService(AlarmManager.class).set(AlarmManager.ELAPSED_REALTIME,
                SystemClock.elapsedRealtime()+TimeUnit.DAYS.toMillis(1),alarm(c));
        return true;
    }

    @Override public void onReceive(Context c,Intent intent) {
        if(!prefs(c).getBoolean("support_pending",false))return;
        prefs(c).edit().remove("support_pending").apply();
        if(Build.VERSION.SDK_INT>=33 && c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                !=PackageManager.PERMISSION_GRANTED)return;
        NotificationManager manager=c.getSystemService(NotificationManager.class);
        if(!manager.areNotificationsEnabled())return;
        PendingIntent open=PendingIntent.getActivity(c,ID,repository(),PendingIntent.FLAG_IMMUTABLE);
        manager.notify(ID,new Notification.Builder(c,CHANNEL)
                .setSmallIcon(R.drawable.ic_star)
                .setContentTitle("Star RustPDF on GitHub")
                .setContentText("Your reminder to visit the project and tap Star.")
                .setContentIntent(open).setAutoCancel(true)
                .setTimeoutAfter(TimeUnit.DAYS.toMillis(1)).build());
    }
}
