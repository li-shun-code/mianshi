package com.mianshi.config;

import lombok.Data;
import org.springframework.boot.context.properties.ConfigurationProperties;

@Data
@ConfigurationProperties(prefix = "app")
public class AppProperties {

    private Storage storage = new Storage();
    private Tts tts = new Tts();

    @Data
    public static class Storage {
        private String dataDir = "./data";
    }

    @Data
    public static class Tts {
        private String mode = "websocket";
        private String defaultVoice = "zh-CN-YunxiNeural";
        private String defaultRate = "+0%";
        private String wsHost = "speech.platform.bing.com";
        private String wsPath = "/consumer/speech/tts/cognitiveservices/websocket/v1";
        private String clientToken = "";
        private String gecVersion = "1-143.0.3650.75";

        public String getWsUrl() {
            return "wss://" + wsHost + wsPath;
        }
    }
}
