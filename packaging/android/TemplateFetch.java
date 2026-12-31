package com.exomotion;

import android.content.Context;
import java.net.URL;
import javax.net.ssl.HttpsURLConnection;
import java.io.*;

/** Private, bounded download bridge used by the UI and MCP service alike. */
final class TemplateFetch {
    /** Bounded network transfer for the native Rust template registry. */
    static void download(Context context, String endpoint, String path, long limit) throws IOException {
        URL url = new URL(endpoint);
        String host = url.getHost();
        boolean allowed = ("drive.usercontent.google.com".equals(host)
                && "/download".equals(url.getPath())
                && "id=1YztVgNjnQJYgA_DflQUzUaNZV4rrmTYS&export=download".equals(url.getQuery()))
                || (("api.github.com".equals(host) || "raw.githubusercontent.com".equals(host))
                && url.getQuery() == null && url.getPath().matches("/[a-zA-Z0-9_./-]+"));
        if (!allowed || !"https".equals(url.getProtocol()) || url.getUserInfo()!=null
                || url.getPort()!=-1 || url.getRef()!=null || limit<=0 || limit>64L*1024*1024) {
            throw new IOException("Invalid template download");
        }
        File destination = new File(path).getCanonicalFile();
        File privateTemplates = new File(context.getFilesDir(), "templates").getCanonicalFile();
        if (!destination.getPath().startsWith(privateTemplates.getPath()+File.separator)) {
            throw new IOException("Template download must stay in app-private storage");
        }
        HttpsURLConnection conn=(HttpsURLConnection) url.openConnection();
        try {
            conn.setConnectTimeout(8000);
            conn.setReadTimeout(8000);
            conn.setInstanceFollowRedirects(false);
            conn.setUseCaches(false);
            conn.setRequestProperty("User-Agent", "ExoMotion-Templates");
            if (conn.getResponseCode()!=200 || conn.getContentLengthLong()>limit) {
                throw new IOException("Template service unavailable or oversized");
            }
            long timeout=(endpoint.endsWith("/exo.json") || endpoint.endsWith("/exo-folder.json") || endpoint.endsWith("/exo-skills.json") || endpoint.endsWith("/commits/HEAD") || "drive.usercontent.google.com".equals(host)) ? 15000L : 90000L;
            long deadline=android.os.SystemClock.elapsedRealtime()+timeout, total=0L;
            try (InputStream in=conn.getInputStream(); FileOutputStream out=new FileOutputStream(destination)) {
                byte[] block=new byte[32768];
                for (int n; (n=in.read(block))!=-1;) {
                    total+=n;
                    if(total>limit || android.os.SystemClock.elapsedRealtime()>deadline) {
                        throw new IOException("Template download exceeded resource limit");
                    }
                    out.write(block,0,n);
                }
                if(total==0) throw new IOException("Empty template download");
                out.getFD().sync();
            }
        } finally {
            conn.disconnect();
        }
    }

}
