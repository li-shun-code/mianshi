#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

if docker compose version >/dev/null 2>&1; then
    COMPOSE_CMD=(docker compose)
elif command -v docker-compose >/dev/null 2>&1; then
    COMPOSE_CMD=(docker-compose)
else
    echo "未检测到 Docker Compose，请先安装 Docker Desktop 或 docker-compose。"
    exit 1
fi

if ! docker info >/dev/null 2>&1; then
    echo "Docker 守护进程未运行，请先启动 Docker。"
    exit 1
fi

ensure_env_file() {
    if [ ! -f ".env" ]; then
        cp .env.example .env
        echo "已自动生成默认 .env（大模型可在启动后直接于页面「模型配置」中加密配置）。"
    fi
}

build_jar_locally() {
    local mvn_bin=""
    if command -v mvn >/dev/null 2>&1; then
        mvn_bin="$(command -v mvn)"
    elif [ -x "/opt/homebrew/bin/mvn" ]; then
        mvn_bin="/opt/homebrew/bin/mvn"
    elif [ -x "/usr/local/bin/mvn" ]; then
        mvn_bin="/usr/local/bin/mvn"
    fi

    if [ -n "$mvn_bin" ]; then
        if [ -z "${JAVA_HOME:-}" ] && [ -x "/usr/libexec/java_home" ]; then
            JAVA_HOME=$(/usr/libexec/java_home -v 21 2>/dev/null || true)
            export JAVA_HOME
        fi
        echo "正在使用本地 Maven 缓存快速打包 JAR..."
        "$mvn_bin" -B package -DskipTests
    elif ls target/ai-interviewer-*.jar >/dev/null 2>&1; then
        echo "未检测到本机 mvn，将直接复用已有的 target/ai-interviewer-*.jar。"
    else
        echo "未检测到本机 mvn 且 target/ 中没有预构建 JAR，请先安装 Maven 或执行 mvn package -DskipTests。"
        exit 1
    fi
}

print_ready_info() {
    local port
    port=$(grep -E '^APP_PORT=' .env 2>/dev/null | cut -d'=' -f2 | tr -d '[:space:]' || true)
    port="${port:-8080}"
    echo ""
    echo "============================================================"
    echo "智面 AI（AI 面试官 & 简历工坊）Docker 服务已启动！"
    echo "访问地址：http://localhost:${port}"
    echo "默认账号：admin / admin123"
    echo "数据目录：${SCRIPT_DIR}/data"
    echo "查看日志：./docker-start.sh logs"
    echo "停止服务：./docker-start.sh stop"
    echo "============================================================"
}

ACTION="${1:-start}"

case "$ACTION" in
    up|start)
        ensure_env_file
        mkdir -p data
        build_jar_locally
        echo "正在构建精简运行时镜像并后台启动容器..."
        "${COMPOSE_CMD[@]}" up -d --build
        print_ready_info
        ;;
    rebuild)
        ensure_env_file
        mkdir -p data
        build_jar_locally
        echo "正在无缓存重新构建并启动..."
        "${COMPOSE_CMD[@]}" build --no-cache
        "${COMPOSE_CMD[@]}" up -d
        print_ready_info
        ;;
    stop|down)
        echo "正在停止服务..."
        "${COMPOSE_CMD[@]}" down
        echo "服务已停止。"
        ;;
    restart)
        echo "正在重启服务..."
        "${COMPOSE_CMD[@]}" restart
        print_ready_info
        ;;
    logs)
        "${COMPOSE_CMD[@]}" logs -f --tail=100
        ;;
    status|ps)
        "${COMPOSE_CMD[@]}" ps
        ;;
    *)
        echo "用法: ./docker-start.sh [start|stop|restart|rebuild|logs|status]"
        exit 1
        ;;
esac
