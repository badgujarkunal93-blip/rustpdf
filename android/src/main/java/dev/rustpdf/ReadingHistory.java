package dev.rustpdf;

import android.content.*;
import android.graphics.*;
import android.net.Uri;
import java.io.*;
import java.util.*;
import java.util.concurrent.Executor;
import org.json.*;

/** Only keep documents that Android allows us to reopen after a restart. */
final class ReadingHistory {
    static final class Entry {
        final Uri uri;
        final String id;
        String title;
        int page, total;
        float zoom=1, pan;
        Entry(Uri uri,String id) { this.uri=uri; this.id=id; }
    }

    final List<Entry> entries=new ArrayList<>();
    private final Context context;
    private final SharedPreferences prefs;
    private final Executor io;

    ReadingHistory(Context context,Executor io) {
        this.context=context;
        this.io=io;
        prefs=context.getSharedPreferences("reading",Context.MODE_PRIVATE);
        try {
            JSONArray list=new JSONArray(prefs.getString("recent","[]"));
            for(int i=0;i<list.length();i++) {
                JSONObject item=list.getJSONObject(i);
                Entry e=new Entry(Uri.parse(item.getString("uri")),item.getString("id"));
                e.title=item.getString("title");
                e.page=item.getInt("page");
                e.total=item.getInt("total");
                e.zoom=(float)item.optDouble("zoom",1);
                e.pan=(float)item.optDouble("pan",0);
                entries.add(e);
            }
        } catch(JSONException ignored) { }
    }

    void save() {
        JSONArray list=new JSONArray();
        try {
            for(Entry e:entries) list.put(new JSONObject().put("uri",e.uri.toString()).put("id",e.id)
                    .put("title",e.title).put("page",e.page).put("total",e.total)
                    .put("zoom",e.zoom).put("pan",e.pan));
            prefs.edit().putString("recent",list.toString()).apply();
        } catch(JSONException ignored) { }
    }

    File cover(Entry e) { return new File(context.getCacheDir(),"cover-"+e.id+".jpg"); }

    Entry remember(Uri uri,String title,int total,Bitmap first) {
        if(uri==null)return null;
        Entry found=null;
        for(Entry e:entries)if(e.uri.equals(uri))found=e;
        if(found==null) {
            try {
                context.getContentResolver().takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch(SecurityException | IllegalArgumentException denied) { return null; }
            found=new Entry(uri,UUID.randomUUID().toString());
        }
        entries.remove(found);
        found.title=title;
        found.total=total;
        found.page=Math.min(found.page,total-1);
        entries.add(0,found);
        if(entries.size()>5)remove(entries.get(entries.size()-1));
        else save();
        File target=cover(found);
        io.execute(()->{
            float ratio=Math.min(144f/first.getWidth(),192f/first.getHeight());
            try(FileOutputStream out=new FileOutputStream(target)) {
                Bitmap thumb=Bitmap.createScaledBitmap(first,Math.max(1,Math.round(first.getWidth()*ratio)),
                        Math.max(1,Math.round(first.getHeight()*ratio)),true);
                thumb.compress(Bitmap.CompressFormat.JPEG,85,out);
            } catch(IOException | OutOfMemoryError ignored) { target.delete(); }
        });
        return found;
    }

    void remove(Entry e) {
        entries.remove(e);
        save();
        release(e);
    }

    // Keep the original order and read grants until the undo window closes.
    private List<Entry> beforeRemoval;

    int stageRemoval(Entry entry) {
        if(beforeRemoval==null)beforeRemoval=new ArrayList<>(entries);
        if(entry==null)entries.clear();
        else entries.remove(entry);
        return beforeRemoval.size()-entries.size();
    }

    void finishRemoval(boolean undo) {
        if(beforeRemoval==null)return;
        if(undo) {
            entries.clear();
            entries.addAll(beforeRemoval);
        } else {
            save();
            for(Entry entry:beforeRemoval)if(!entries.contains(entry))release(entry);
        }
        beforeRemoval=null;
    }

    private void release(Entry e) {
        try {
            context.getContentResolver().releasePersistableUriPermission(e.uri,Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch(SecurityException | IllegalArgumentException ignored) { }
        io.execute(()->cover(e).delete());
    }
}
