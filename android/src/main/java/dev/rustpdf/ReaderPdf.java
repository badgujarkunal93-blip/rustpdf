package dev.rustpdf;

import android.graphics.RectF;
import com.tom_roush.pdfbox.contentstream.operator.Operator;
import com.tom_roush.pdfbox.cos.*;
import com.tom_roush.pdfbox.io.MemoryUsageSetting;
import com.tom_roush.pdfbox.pdfparser.PDFStreamParser;
import com.tom_roush.pdfbox.pdfwriter.ContentStreamWriter;
import com.tom_roush.pdfbox.pdmodel.*;
import com.tom_roush.pdfbox.pdmodel.common.*;
import com.tom_roush.pdfbox.pdmodel.font.PDType1Font;
import com.tom_roush.pdfbox.pdmodel.graphics.state.PDExtendedGraphicsState;
import com.tom_roush.pdfbox.text.*;
import com.tom_roush.pdfbox.util.Matrix;
import java.io.*;
import java.util.*;

/** Reader coordinates are fractions of the rotated, cropped page, measured from top left. */
final class ReaderPdf {
    static final class Run {
        final int operator;
        int start=-1,end;
        final StringBuilder text=new StringBuilder();
        final RectF bounds=new RectF();
        float advance;
        boolean editable;
        Run(int index) {operator=index;}
    }

    static final class Layer extends PDFTextStripper {
        final List<Run> runs=new ArrayList<>();
        final StringBuilder text=new StringBuilder();
        final List<RectF> boxes=new ArrayList<>();
        final float width,height;
        private Run active;
        private final int rotation;
        private int depth,ordinal;
        private RectF previous;

        Layer(PDDocument doc,PDPage page) throws IOException {
            document=doc;
            PDRectangle crop=page.getCropBox();
            rotation=page.getRotation();
            boolean sideways=rotation%180!=0;
            width=sideways?crop.getHeight():crop.getWidth();
            height=sideways?crop.getWidth():crop.getHeight();
            if (!(width>0 && height>0)) throw new IOException("Invalid page size");
            setStartPage(0);
            setShouldSeparateByBeads(false);
            processPage(page);
        }

        @Override protected void writePage() {} // Collect positions directly in content order.

        @Override protected void processOperator(Operator op,List<COSBase> args) throws IOException {
            boolean outer=depth++==0;
            Run saved=active;
            try {
                if (outer) ordinal++;
                String name=op.getName();
                boolean simple=name.equals("Tj") || name.equals("TJ");
                if (simple || name.equals("'") || name.equals("\"")) {
                    active=new Run(ordinal);
                    runs.add(active);
                    Matrix before=getTextMatrix();
                    float start=before==null?0:before.getTranslateX();
                    var state=getGraphicsState().getTextState();
                    float scale=state.getFontSize()*state.getHorizontalScaling()/100f;
                    active.editable=outer && simple && before!=null && scale>0 &&
                            state.getFont()!=null && !state.getFont().isVertical() &&
                            getCurrentPage().getRotation()==0 && state.getRenderingMode().isFill()
                            && !state.getRenderingMode().isClip();
                    super.processOperator(op,args);
                    if (active.editable) {
                        active.advance=(getTextMatrix().getTranslateX()-start)*1000/(scale*before.getScaleX());
                        active.editable=Float.isFinite(active.advance) && active.advance>0 &&
                                active.text.length()<=500;
                    }
                } else super.processOperator(op,args);
            } finally {
                depth--;
                active=saved;
            }
        }

        @Override protected void processTextPosition(TextPosition p) {
            String value=p.getUnicode();
            if (active==null) return;
            if (value==null || value.isEmpty()) {active.editable=false;return;}
            if (text.length()>250000) throw new IllegalArgumentException("Too much text on this page");
            float h=Math.max(1,p.getHeight()*1.35f);
            float x=p.getX(), y=p.getY(),w=p.getWidthDirAdj();
            int angle=(rotation+Math.round(p.getDir()))%360;
            RectF box=switch (angle) {
                case 90 -> new RectF((x-h*.23f)/width,y/height,(x+h)/width,(y+w)/height);
                case 180 -> new RectF((x-w)/width,(y-h*.23f)/height,x/width,(y+h)/height);
                case 270 -> new RectF((x-h)/width,(y-w)/height,(x+h*.23f)/width,y/height);
                default -> new RectF(x/width,(y-h)/height,(x+w)/width,(y+h*.23f)/height);
            };
            if (box.isEmpty() || !box.intersect(0,0,1,1)) {
                active.editable=false;
                return;
            }
            if (previous!=null && !Character.isWhitespace(value.charAt(0)) &&
                    !Character.isWhitespace(text.charAt(text.length()-1))) {
                boolean vertical=angle%180!=0;
                boolean line=vertical?Math.abs(previous.left-box.left)>box.width()*.5f:
                        Math.abs(previous.bottom-box.bottom)>box.height()*.5f;
                float gap=switch (angle) {
                    case 90 -> (box.top-previous.bottom)*height;
                    case 180 -> (previous.left-box.right)*width;
                    case 270 -> (previous.top-box.bottom)*height;
                    default -> (box.left-previous.right)*width;
                };
                if (line || gap>Math.max(1,p.getWidthOfSpace()*.4f)) {
                    text.append(line?'\n':' ');
                    boxes.add(null);
                }
                if (line && !active.bounds.isEmpty()) active.editable=false;
            }
            Matrix m=p.getTextMatrix();
            if (m.getScaleX()<=0 || m.getScaleY()<=0 || Math.abs(m.getShearX())>.01f ||
                    Math.abs(m.getShearY())>.01f) active.editable=false;
            previous=box;
            active.bounds.union(box);
            if (active.start<0) active.start=text.length();
            active.text.append(value);
            text.append(value);
            active.end=text.length();
            for (int i=0;i<value.length();i++) boxes.add(box);
        }

        // Search the visible draft. Original operators are stable across parses of this file.
        void includeEdits(int page,List<Edit> edits) throws IOException {
            for (Edit edit:edits) {
                if (edit.page!=page || edit.value==null) continue;
                if (edit.source!=null) {
                    for (int i=edit.source.start;i<edit.source.end;i++) {
                        text.setCharAt(i,' ');
                        boxes.set(i,null);
                    }
                }
                RectF b=edit.areas.get(0);
                float size=b.height()*height*.8f*edit.ratio/width;
                float x=b.left;
                text.append('\n');
                boxes.add(null);
                for (int i=0;i<edit.value.length();i++) {
                    String ch=edit.value.substring(i,i+1);
                    float next=x+PDType1Font.HELVETICA.getStringWidth(ch)*size/1000;
                    boxes.add(new RectF(x,b.top,next,b.bottom));
                    text.append(ch);
                    x=next;
                }
            }
        }

        List<RectF> range(int start,int end) {
            List<RectF> lines=new ArrayList<>();
            RectF line=null;
            for (int i=start;i<end;i++) {
                RectF b=boxes.get(i);
                if (b==null) continue;
                if (line==null || Math.abs(line.bottom-b.bottom)>b.height()*.5f ||
                        b.left-line.right>2*b.height()*height/width) {
                    line=new RectF(b);
                    lines.add(line);
                } else line.union(b);
            }
            return lines;
        }

    }

    // Points use the same rotated page coordinates as text boxes. Width is a fraction of page width.
    static final class Stroke {
        final List<android.graphics.PointF> points=new ArrayList<>();
        final float thickness;
        final int color;
        Stroke(float thickness,int color) {
            this.thickness=thickness;
            this.color=color;
        }

        private final android.graphics.Path path=new android.graphics.Path();
        private final android.graphics.Paint brush=new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        private float lastWidth,lastHeight;
        private int drawn;

        void paint(android.graphics.Canvas canvas,float w,float h) {
            if (points.isEmpty()) return;
            var first=points.get(0);
            if (lastWidth!=w || lastHeight!=h) {
                lastWidth=w;
                lastHeight=h;
                brush.setColor(color);
                brush.setStyle(android.graphics.Paint.Style.STROKE);
                brush.setStrokeCap(android.graphics.Paint.Cap.ROUND);
                brush.setStrokeJoin(android.graphics.Paint.Join.ROUND);
                brush.setStrokeWidth(thickness*w);
                path.rewind();
                path.moveTo(first.x*w,first.y*h);
                drawn=1;
            }
            while (drawn<points.size()) {
                var point=points.get(drawn++);
                path.lineTo(point.x*w,point.y*h);
            }
            if (points.size()==1) canvas.drawPoint(first.x*w,first.y*h,brush);
            else canvas.drawPath(path,brush);
        }

        void write(PDPageContentStream out,float w,float h) throws IOException {
            var state=new PDExtendedGraphicsState();
            state.setStrokingAlphaConstant(android.graphics.Color.alpha(color)/255f);
            out.setGraphicsStateParameters(state);
            out.setStrokingColor(android.graphics.Color.red(color)/255f,android.graphics.Color.green(color)/255f,
                    android.graphics.Color.blue(color)/255f);
            out.setLineWidth(thickness*w);
            out.setLineCapStyle(1);
            out.setLineJoinStyle(1);
            var first=points.get(0);
            out.moveTo(first.x*w,(1-first.y)*h);
            for (var point:points) out.lineTo(point.x*w,(1-point.y)*h);
            out.stroke();
        }
    }

    static final class Edit {
        final int page;
        final Stroke stroke;
        final List<RectF> areas;
        final String value;
        final Run source;
        final float ratio;
        Edit(int page,Stroke stroke) {
            this.page=page;
            this.stroke=stroke;
            areas=Collections.emptyList();
            value=null;
            source=null;
            ratio=0;
        }
        Edit(int page,List<RectF> areas,String value,Run source,float ratio) {
            this.page=page;
            this.stroke=null;
            this.areas=areas;
            this.value=value;
            this.source=source;
            this.ratio=ratio;
        }
    }

    static PDDocument open(File file) throws IOException {
        PDDocument doc=PDDocument.load(file,MemoryUsageSetting.setupMixed(12L<<20).setTempDir(file.getParentFile()));
        if (doc.isEncrypted()) {
            doc.close();
            throw new IOException("Unlock the PDF first.");
        }
        return doc;
    }

    // Keep the original text cursor advance so adjacent runs retain their positions.
    private static void removeRuns(PDDocument doc,PDPage page,Map<Integer,Run> remove) throws IOException {
        PDFStreamParser parser=new PDFStreamParser(page);
        parser.parse();
        List<Object> tokens=parser.getTokens();
        int ordinal=0;
        for (int i=0;i<tokens.size();i++) {
            if (!(tokens.get(i) instanceof Operator op)) continue;
            Run run=remove.remove(++ordinal);
            if (run==null) continue;
            if (i==0 || !(op.getName().equals("Tj") && tokens.get(i-1) instanceof COSString ||
                    op.getName().equals("TJ") && tokens.get(i-1) instanceof COSArray))
                throw new IOException("Unable to locate the selected text.");
            COSArray skip=new COSArray();
            skip.add(new COSFloat(-run.advance));
            tokens.set(i-1,skip);
            tokens.set(i,Operator.getOperator("TJ"));
        }
        if (!remove.isEmpty()) throw new IOException("Unable to replace this text.");
        PDStream stream=new PDStream(doc);
        try (OutputStream out=stream.createOutputStream(COSName.FLATE_DECODE)) {
            new ContentStreamWriter(out).writeTokens(tokens);
        }
        page.setContents(stream);
    }

    private static Matrix display(PDPage page) {
        PDRectangle b=page.getCropBox();
        float x=b.getLowerLeftX(),y=b.getLowerLeftY();
        return switch(page.getRotation()) {
            case 90 -> new Matrix(0,1,-1,0,b.getUpperRightX(),y);
            case 180 -> new Matrix(-1,0,0,-1,b.getUpperRightX(),b.getUpperRightY());
            case 270 -> new Matrix(0,-1,1,0,x,b.getUpperRightY());
            default -> Matrix.getTranslateInstance(x,y);
        };
    }

    static void save(File input,File output,List<Edit> edits) throws IOException {
        Map<Integer,List<Edit>> pages=new TreeMap<>();
        for (Edit edit:edits) pages.computeIfAbsent(edit.page,k->new ArrayList<>()).add(edit);
        try (PDDocument doc=open(input)) {
            if (!doc.getCurrentAccessPermission().canModify()) throw new IOException("Editing is restricted.");
            for (var entry:pages.entrySet()) {
                PDPage page=doc.getPage(entry.getKey());
                Map<Integer,Run> remove=new HashMap<>();
                for (Edit edit:entry.getValue()) if (edit.source!=null) remove.put(edit.source.operator,edit.source);
                if (!remove.isEmpty()) removeRuns(doc,page,remove);
                // Inherited resource dictionaries may be shared with other pages.
                COSBase contents=page.getCOSObject().getDictionaryObject(COSName.CONTENTS);
                if (contents instanceof COSArray shared) {
                    COSArray copy=new COSArray();
                    copy.addAll(shared);
                    page.getCOSObject().setItem(COSName.CONTENTS,copy);
                }
                PDResources old=page.getResources();
                COSDictionary local=old==null?new COSDictionary():new COSDictionary(old.getCOSObject());
                for (COSName key:new COSName[]{COSName.FONT,COSName.EXT_G_STATE})
                    if (local.getDictionaryObject(key) instanceof COSDictionary d) local.setItem(key,new COSDictionary(d));
                page.setResources(new PDResources(local));
                try (PDPageContentStream out=new PDPageContentStream(doc,page,
                        PDPageContentStream.AppendMode.APPEND,true,true)) {
                    out.transform(display(page));
                    out.setNonStrokingColor(0f,0f,0f);
                    PDRectangle crop=page.getCropBox();
                    float w=page.getRotation()%180==0?crop.getWidth():crop.getHeight();
                    float h=page.getRotation()%180==0?crop.getHeight():crop.getWidth();
                    PDExtendedGraphicsState yellow=new PDExtendedGraphicsState();
                    yellow.setNonStrokingAlphaConstant(.38f);
                    for (Edit edit:entry.getValue()) {
                        out.saveGraphicsState();
                        if (edit.stroke!=null) edit.stroke.write(out,w,h);
                        else if (edit.value==null) {
                            out.setGraphicsStateParameters(yellow);
                            out.setNonStrokingColor(1f,.84f,0f);
                            for (RectF b:edit.areas) out.addRect(b.left*w,(1-b.bottom)*h,b.width()*w,b.height()*h);
                            out.fill();
                        } else {
                            RectF b=edit.areas.get(0);
                            out.beginText();
                            out.setFont(PDType1Font.HELVETICA,b.height()*h*.8f);
                            out.setHorizontalScaling(edit.ratio*100);
                            out.newLineAtOffset(b.left*w,(1-b.top-b.height()*.8f)*h);
                            out.showText(edit.value);
                            out.endText();
                        }
                        out.restoreGraphicsState();
                    }
                }
            }
            doc.save(output);
        }
    }
}
