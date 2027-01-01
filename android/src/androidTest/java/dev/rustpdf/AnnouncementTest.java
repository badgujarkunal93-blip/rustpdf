package dev.rustpdf;

import android.app.Instrumentation;
import android.content.*;
import android.view.*;
import android.widget.TextView;
import androidx.test.platform.app.InstrumentationRegistry;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class AnnouncementTest {
    private JSONObject feed() throws JSONException {
        JSONObject m=new JSONObject().put("id","notice_1").put("title","A new app")
                .put("text","Try another offline tool.").put("kind","app")
                .put("url","https://example.org/docs").put("platforms",new JSONArray().put("android"));
        return new JSONObject().put("schema",1).put("message",m);
    }

    @Test public void platformFilteringAndWithdrawal() throws Exception {
        JSONObject f=feed();
        assertEquals("notice_1",Announcement.parse(f).id());
        assertNull(Announcement.parse(f.put("schema",2)));
        f=feed();
        f.getJSONObject("message").put("platforms",new JSONArray().put("windows"));
        assertNull(Announcement.parse(f));
        assertNull(Announcement.parse(f.put("message",JSONObject.NULL)));
    }

    @Test public void validateContentAndDestinations() throws Exception {
        JSONObject f=feed();
        JSONObject m=f.getJSONObject("message");
        for(String bad:new String[]{"javascript:alert(1)","http://example.org","file:///a","https://user@example.org","https://missing host"})
            assertNull(Announcement.parse(f.put("message",m.put("url",bad))));
        m.put("kind","star").put("url","https://other.example");
        assertEquals("https://github.com/badgujarkunal93-blip/rustpdf",Announcement.parse(f).url());
        m.put("kind","custom").put("url","");
        assertEquals("",Announcement.parse(f).url());
        m.put("id","invalid id");
        assertNull(Announcement.parse(f));
        m.put("id","valid-1").put("title",new String(new char[61]).replace('\0','a'));
        assertNull(Announcement.parse(f));
        m.put("title","News").put("text","hidden\u202econtent");
        assertNull(Announcement.parse(f));
    }

    private View find(View view,String value) {
        if(value.equals(view.getContentDescription()) ||
                (view instanceof TextView text && value.equals(text.getText().toString())))return view;
        if(view instanceof ViewGroup group)for(int i=0;i<group.getChildCount();i++) {
            View match=find(group.getChildAt(i),value);
            if(match!=null)return match;
        }
        return null;
    }

    @Test public void homeCardRespectsDismissalWithdrawalAndOptOut() throws Exception {
        Instrumentation runner=InstrumentationRegistry.getInstrumentation();
        Context c=runner.getTargetContext();
        SharedPreferences prefs=c.getSharedPreferences("appearance",Context.MODE_PRIVATE);
        String seen=prefs.getString("seen_announcement",null);
        boolean news=prefs.getBoolean("check_announcements",true),tour=prefs.getBoolean("tour_done",false);
        prefs.edit().remove("seen_announcement").putBoolean("check_announcements",true).putBoolean("tour_done",false).apply();
        Announcement item=Announcement.parse(feed());
        MainActivity activity=(MainActivity)runner.startActivitySync(
                new Intent(c,MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        try {
            runner.runOnMainSync(()->{
                View home=activity.findViewById(android.R.id.content);
                activity.setAnnouncement(item);
                assertNotNull(find(home,item.title()));
                assertNotNull(find(home,"Open example.org"));
                activity.setAnnouncement(null);
                assertNull(find(home,item.title()));
                activity.setAnnouncement(item);
                assertTrue(find(home,"Dismiss announcement").performClick());
                activity.setAnnouncement(item);
                assertNull(find(home,item.title()));
                prefs.edit().remove("seen_announcement").putBoolean("check_announcements",false).apply();
                activity.setAnnouncement(item);
                assertNull(find(home,item.title()));
            });
        } finally {
            runner.runOnMainSync(activity::finish);
            prefs.edit().putString("seen_announcement",seen).putBoolean("check_announcements",news).putBoolean("tour_done",tour).apply();
        }
    }

    @Test public void onlyStableAndroidPackagesTriggerUpdates() throws Exception {
        String name="RustPDF-0.6.2-universal.apk";
        String url="https://github.com/badgujarkunal93-blip/rustpdf/releases/download/android-v0.6.2/"+name;
        JSONObject asset=new JSONObject().put("name",name).put("state","uploaded").put("browser_download_url",url);
        JSONObject item=new JSONObject().put("tag_name","android-v0.6.2").put("assets",new JSONArray().put(asset));
        JSONArray releases=new JSONArray().put(item);
        assertEquals(url,ReleaseCheck.find(releases,"0.6.1").url());
        assertNull(ReleaseCheck.find(releases,"0.6.2"));
        item.put("prerelease",true);
        assertNull(ReleaseCheck.find(releases,"0.6.1"));
        item.put("prerelease",false).put("tag_name","desktop-v0.6.2");
        assertNull(ReleaseCheck.find(releases,"0.6.1"));
    }
}
