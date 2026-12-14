# Slim Runtime Image (JRE 21 + Edge-TTS + CJK Font)
# 本地先用 Maven 缓存秒打 JAR，避免在 Docker 内重复拉取 200MB+ Maven 镜像和重复下载依赖
FROM eclipse-temurin:21-jre-jammy

ENV TZ=Asia/Shanghai \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8 \
    JAVA_OPTS="-Xms256m -Xmx1024m"

WORKDIR /app

# 切换国内镜像源并仅安装轻量中文字体（fonts-droid-fallback 约 3MB，跳过百兆级 noto-cjk）
RUN sed -i 's|http://archive.ubuntu.com|https://mirrors.aliyun.com|g; s|http://security.ubuntu.com|https://mirrors.aliyun.com|g; s|http://ports.ubuntu.com|https://mirrors.aliyun.com|g' /etc/apt/sources.list \
    && apt-get update && apt-get install -y --no-install-recommends \
        python3 \
        python3-pip \
        fonts-droid-fallback \
        tzdata \
    && pip3 install --no-cache-dir -i https://pypi.tuna.tsinghua.edu.cn/simple edge-tts \
    && rm -rf /var/lib/apt/lists/*

COPY target/ai-interviewer-*.jar /app/app.jar

RUN mkdir -p /app/data

EXPOSE 8080

VOLUME ["/app/data"]

ENTRYPOINT ["sh", "-c", "exec java $JAVA_OPTS -jar /app/app.jar"]
