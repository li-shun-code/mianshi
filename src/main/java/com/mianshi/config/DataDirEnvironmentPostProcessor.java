package com.mianshi.config;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.env.EnvironmentPostProcessor;
import org.springframework.core.env.ConfigurableEnvironment;

import java.nio.file.Files;
import java.nio.file.Path;

/**
 * Ensures the local SQLite &amp; upload data directories exist before HikariCP opens the SQLite file.
 */
public class DataDirEnvironmentPostProcessor implements EnvironmentPostProcessor {

    @Override
    public void postProcessEnvironment(ConfigurableEnvironment environment, SpringApplication application) {
        String dataDir = environment.getProperty("app.storage.data-dir", "./data");
        try {
            Path root = Path.of(dataDir);
            Files.createDirectories(root);
            Files.createDirectories(root.resolve("uploads/tmp"));
            Files.createDirectories(root.resolve("knowledge"));
            Files.createDirectories(root.resolve("tts_cache"));
        } catch (Exception e) {
            throw new IllegalStateException("Failed to create local data directories under " + dataDir, e);
        }
    }
}
