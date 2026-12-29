package dev.rustpdf;

import android.graphics.Color;
import android.graphics.pdf.PdfDocument;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.*;
import java.nio.file.Files;
import org.junit.*;
import static org.junit.Assert.*;

public class RecoveryTest {
    private File dir;

    @Before public void prepare() throws IOException {
        File cache = InstrumentationRegistry.getInstrumentation().getTargetContext().getCacheDir();
        dir = Files.createTempDirectory(cache.toPath(), "recovery").toFile();
    }

    @After public void clean() {
        if (dir != null) Engine.clear(dir);
    }

    private File createPdf(int pages) throws IOException {
        File file = new File(dir, "input.pdf");
        PdfDocument pdf = new PdfDocument();
        try (OutputStream out = new FileOutputStream(file)) {
            for (int i = 1; i <= pages; i++) {
                PdfDocument.Page page = pdf.startPage(new PdfDocument.PageInfo.Builder(400,600,i).create());
                page.getCanvas().drawColor(Color.rgb(i % 256, 80, 150));
                pdf.finishPage(page);
            }
            pdf.writeTo(out);
        } finally {
            pdf.close();
        }
        return file;
    }

    private File extract(File input, String range) throws Exception {
        File output = new File(dir, "result.pdf");
        Engine.execute(Tool.EXTRACT, new String[]{input.getPath()}, new String[]{range}, output);
        return output;
    }

    private void reject(File input, String range) throws Exception {
        byte[] original = Files.readAllBytes(input.toPath());
        try {
            extract(input, range);
            fail("Invalid extraction succeeded");
        } catch (IOException expected) {
            assertEquals(0, new File(dir, "result.pdf").length());
        }
        assertArrayEquals(original, Files.readAllBytes(input.toPath()));
    }

    @Test public void malformedInputThenValidExport() throws Exception {
        File broken = new File(dir, "broken.pdf");
        Files.write(broken.toPath(), new byte[0]);
        reject(broken, "1");
        Files.write(broken.toPath(), "%PDF-1.7\n1 0 obj\n".getBytes("US-ASCII"));
        reject(broken, "1");
        try (Document result = new Document(extract(createPdf(2), "2"))) {
            assertEquals(1, result.renderer.getPageCount());
        }
    }

    @Test public void outOfRangeThenValidExport() throws Exception {
        File input = createPdf(2);
        reject(input, "3");
        try (Document result = new Document(extract(input, "1-2"))) {
            assertEquals(2, result.renderer.getPageCount());
        }
    }

    @Test public void interruptedImportRollsBackOnlyItsBatch() throws Exception {
        File previous = createPdf(1);
        byte[] original = Files.readAllBytes(previous.toPath());
        try {
            Engine.importBatch(dir, batch -> {
                Files.copy(previous.toPath(), new File(batch, "first.pdf").toPath());
                try (OutputStream out = new FileOutputStream(new File(batch, "second.pdf"))) {
                    out.write(new byte[8192]);
                    throw new IOException("Simulated storage full");
                }
            });
            fail("Storage failure was ignored");
        } catch (IOException expected) {
            assertEquals("Simulated storage full", expected.getMessage());
        }
        assertArrayEquals(new File[]{previous}, dir.listFiles());
        assertArrayEquals(original, Files.readAllBytes(previous.toPath()));
        Engine.importBatch(dir, batch ->
                Files.copy(previous.toPath(), new File(batch, "retry.pdf").toPath()));
        assertEquals(2, dir.listFiles().length);
    }

    @Test public void clearRecentPdfsKeepsOriginals() throws Exception {
        android.content.Context context=new android.content.ContextWrapper(
                InstrumentationRegistry.getInstrumentation().getTargetContext()) {
            @Override public File getCacheDir() { return dir; }
            @Override public android.content.SharedPreferences getSharedPreferences(String name,int mode) {
                return super.getSharedPreferences("test-reading",mode);
            }
        };
        ReadingHistory history=new ReadingHistory(context,Runnable::run);
        File original=createPdf(2);
        byte[] bytes=Files.readAllBytes(original.toPath());
        for(int i=0;i<3;i++) {
            ReadingHistory.Entry e=new ReadingHistory.Entry(
                    android.net.Uri.parse("content://dev.rustpdf.debug.fixture/"+i),"fixture-"+i);
            e.title="Sample "+i;
            e.total=2;
            e.page=1;
            history.entries.add(e);
            assertTrue(history.cover(e).createNewFile());
        }
        history.save();
        ReadingHistory reopened=new ReadingHistory(context,Runnable::run);
        assertEquals(3,reopened.entries.size());
        assertEquals(1,reopened.stageRemoval(reopened.entries.get(1)));
        assertEquals(3,reopened.stageRemoval(null));
        assertTrue(reopened.entries.isEmpty());
        reopened.finishRemoval(true);
        assertEquals(3,reopened.entries.size());
        assertEquals("Sample 1",reopened.entries.get(1).title);
        assertEquals(1,reopened.entries.get(1).page);
        assertTrue(reopened.cover(reopened.entries.get(1)).exists());
        reopened.stageRemoval(null);
        reopened.finishRemoval(false);
        assertTrue(reopened.entries.isEmpty());
        assertTrue(new ReadingHistory(context,Runnable::run).entries.isEmpty());
        assertArrayEquals(new File[]{original},dir.listFiles());
        assertArrayEquals(bytes,Files.readAllBytes(original.toPath()));
    }

    @Test public void repeatedRandomAccess() throws Exception {
        File input = createPdf(500);
        for (int pass = 0; pass < 4; pass++) {
            try (Document pdf = new Document(input)) {
                assertEquals(500, pdf.renderer.getPageCount());
                for (int index : new int[]{499,0,257,42,498,1}) {
                    File preview = new File(dir, "preview.png");
                    pdf.preview(index, preview);
                    android.graphics.Bitmap bitmap = android.graphics.BitmapFactory.decodeFile(preview.getPath());
                    assertNotNull(bitmap);
                    try {
                        assertEquals((index+1)%256, Color.red(bitmap.getPixel(20,20)), 2);
                    } finally { bitmap.recycle(); }
                }
            }
        }
    }
}
