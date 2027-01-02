-keep class dev.rustpdf.Engine { native <methods>; }
-keep enum dev.rustpdf.Tool { *; }

# Optional PDFBox JPEG 2000 codecs. The reader renders pixels with Android PdfRenderer.
-dontwarn com.gemalto.jp2.JP2Decoder
-dontwarn com.gemalto.jp2.JP2Encoder
