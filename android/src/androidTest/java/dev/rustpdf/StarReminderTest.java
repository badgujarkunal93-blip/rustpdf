package dev.rustpdf;

import android.app.NotificationManager;
import android.content.*;
import androidx.test.platform.app.InstrumentationRegistry;
import org.junit.Test;
import static org.junit.Assert.*;

public class StarReminderTest {
    private final Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();

    @Test public void promptThresholdAndDismissal() {
        SharedPreferences p=context.getSharedPreferences("support-test",Context.MODE_PRIVATE);
        p.edit().clear().apply();
        StarReminder.recordUse(p);
        StarReminder.recordUse(p);
        assertFalse(StarReminder.due(p));
        StarReminder.recordUse(p);
        assertTrue(StarReminder.due(p));
        p.edit().putBoolean("support_seen",true).apply();
        StarReminder.recordUse(p);
        assertFalse(StarReminder.due(p));
        assertEquals("https://github.com/badgujarkunal93-blip/rustpdf",
                StarReminder.repository().getDataString());
    }

    @Test public void notificationOnlyOnceAfterOptIn() throws Exception {
        NotificationManager manager=context.getSystemService(NotificationManager.class);
        SharedPreferences p=context.getSharedPreferences("appearance",Context.MODE_PRIVATE);
        StarReminder receiver=new StarReminder();
        p.edit().remove("support_pending").apply();
        receiver.onReceive(context,new Intent());
        assertEquals(0,manager.getActiveNotifications().length);
        if(!manager.areNotificationsEnabled()) {
            assertFalse(StarReminder.schedule(context));
            return;
        }
        try {
            assertTrue(StarReminder.schedule(context));
            receiver.onReceive(context,new Intent());
            assertFalse(p.getBoolean("support_pending",false));
            Thread.sleep(500);
            assertEquals(1,manager.getActiveNotifications().length);
            assertNotNull(manager.getActiveNotifications()[0].getNotification().contentIntent);
            manager.cancelAll();
            receiver.onReceive(context,new Intent());
            Thread.sleep(500);
            assertEquals(0,manager.getActiveNotifications().length);
        } finally {
            StarReminder.dismiss(context);
            p.edit().remove("support_seen").apply();
        }
    }
}
