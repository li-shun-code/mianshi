package com.mianshi.auth;

import org.springframework.stereotype.Component;

import javax.imageio.ImageIO;
import java.awt.*;
import java.awt.geom.AffineTransform;
import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.security.SecureRandom;

@Component
public class CaptchaGenerator {

    private static final String CHARS = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    private static final SecureRandom RANDOM = new SecureRandom();

    public record CaptchaResult(String code, byte[] pngBytes) {}

    public CaptchaResult generate() {
        int width = 128;
        int height = 44;
        StringBuilder code = new StringBuilder(4);
        for (int i = 0; i < 4; i++) {
            code.append(CHARS.charAt(RANDOM.nextInt(CHARS.length())));
        }

        BufferedImage image = new BufferedImage(width, height, BufferedImage.TYPE_INT_RGB);
        Graphics2D g = image.createGraphics();
        try {
            g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
            g.setColor(new Color(248, 250, 252));
            g.fillRect(0, 0, width, height);

            // Subtle noise lines
            for (int i = 0; i < 7; i++) {
                g.setColor(new Color(180 + RANDOM.nextInt(55), 190 + RANDOM.nextInt(55), 210 + RANDOM.nextInt(40)));
                g.setStroke(new BasicStroke(1.2f));
                int x1 = RANDOM.nextInt(width);
                int y1 = RANDOM.nextInt(height);
                int x2 = RANDOM.nextInt(width);
                int y2 = RANDOM.nextInt(height);
                g.drawLine(x1, y1, x2, y2);
            }

            // Noise dots
            for (int i = 0; i < 36; i++) {
                g.setColor(new Color(140 + RANDOM.nextInt(90), 150 + RANDOM.nextInt(90), 180 + RANDOM.nextInt(60)));
                g.fillOval(RANDOM.nextInt(width), RANDOM.nextInt(height), 2, 2);
            }

            // Draw characters with slight rotation
            Font font = new Font(Font.SANS_SERIF, Font.BOLD, 26);
            g.setFont(font);
            for (int i = 0; i < code.length(); i++) {
                double angle = (RANDOM.nextDouble() - 0.5) * 0.45;
                int x = 18 + i * 26;
                int y = 31 + RANDOM.nextInt(4) - 2;
                g.setColor(new Color(30 + RANDOM.nextInt(70), 41 + RANDOM.nextInt(80), 90 + RANDOM.nextInt(110)));
                AffineTransform orig = g.getTransform();
                g.rotate(angle, x, y);
                g.drawString(String.valueOf(code.charAt(i)), x, y);
                g.setTransform(orig);
            }
        } finally {
            g.dispose();
        }

        try (ByteArrayOutputStream baos = new ByteArrayOutputStream()) {
            ImageIO.write(image, "png", baos);
            return new CaptchaResult(code.toString(), baos.toByteArray());
        } catch (Exception e) {
            throw new IllegalStateException("Failed to render captcha image", e);
        }
    }
}
