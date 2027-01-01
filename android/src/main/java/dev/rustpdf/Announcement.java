package dev.rustpdf;

import java.io.IOException;
import java.net.URI;
import org.json.*;

/** Public, plain-text Home card. No account, device identifier or document data. */
record Announcement(String id,String title,String text,String kind,String url) {
    private static final String FEED="https://raw.githubusercontent.com/badgujarkunal93-blip/rustpdf/notifications/announcement.json";
    private static final String REPO="https://github.com/badgujarkunal93-blip/rustpdf";

    static Announcement latest() throws IOException,JSONException {
        return parse(new JSONObject(ReleaseCheck.fetch(FEED,16384)));
    }

    private static boolean valid(String s,int limit) {
        return !s.trim().isEmpty() && s.codePointCount(0,s.length())<=limit
                && s.codePoints().noneMatch(c->(Character.isISOControl(c) && c!='\n')
                    || (c>=0x202a && c<=0x202e) || (c>=0x2066 && c<=0x2069));
    }

    static Announcement parse(JSONObject feed) {
        JSONObject m=feed.optJSONObject("message");
        if(!Integer.valueOf(1).equals(feed.opt("schema")) || m==null)return null;
        JSONArray platforms=m.optJSONArray("platforms");
        boolean android=false;
        if(platforms!=null)for(int i=0;i<platforms.length();i++)android|="android".equals(platforms.opt(i));
        if(!android)return null;
        for(String key:new String[]{"id","title","text","kind","url"})
            if(!(m.opt(key) instanceof String))return null;
        String id=m.optString("id"), title=m.optString("title"), text=m.optString("text");
        String kind=m.optString("kind"), url=m.optString("url");
        if(!id.matches("[a-zA-Z0-9_-]{1,64}") || !valid(title,60) || !valid(text,280))return null;
        if("star".equals(kind))url=REPO;
        else if(!"app".equals(kind) && !"custom".equals(kind))return null;
        if(!url.isEmpty()) {
            try {
                URI link=URI.create(url);
                if(url.length()>2048 || !"https".equals(link.getScheme()) || link.getHost()==null
                        || link.getRawUserInfo()!=null)return null;
            } catch(IllegalArgumentException invalid) {return null;}
        }
        return new Announcement(id,title,text,kind,url);
    }
}
