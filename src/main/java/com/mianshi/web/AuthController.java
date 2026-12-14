package com.mianshi.web;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.auth.CaptchaGenerator;
import com.mianshi.auth.PasswordEncoder;
import com.mianshi.auth.SessionKeys;
import com.mianshi.entity.SysUser;
import com.mianshi.mapper.SysUserMapper;
import jakarta.servlet.http.HttpSession;
import lombok.RequiredArgsConstructor;
import org.springframework.http.CacheControl;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.*;

import java.time.Instant;
import java.util.Map;

@Controller
@RequiredArgsConstructor
public class AuthController {

    private static final long CAPTCHA_TTL_SECONDS = 180;

    private final SysUserMapper sysUserMapper;
    private final PasswordEncoder passwordEncoder;
    private final CaptchaGenerator captchaGenerator;

    @GetMapping("/login")
    public String loginPage(HttpSession session, Model model) {
        if (session.getAttribute(SessionKeys.USER_ID) != null) {
            return "redirect:/";
        }
        return "login";
    }

    @GetMapping("/auth/captcha")
    @ResponseBody
    public ResponseEntity<byte[]> captcha(HttpSession session) {
        CaptchaGenerator.CaptchaResult result = captchaGenerator.generate();
        session.setAttribute(SessionKeys.CAPTCHA_CODE, result.code());
        session.setAttribute(SessionKeys.CAPTCHA_EXPIRE_AT, Instant.now().plusSeconds(CAPTCHA_TTL_SECONDS).toEpochMilli());
        return ResponseEntity.ok()
                .cacheControl(CacheControl.noStore())
                .contentType(MediaType.IMAGE_PNG)
                .body(result.pngBytes());
    }

    @PostMapping("/auth/login")
    public String doLogin(
            @RequestParam String username,
            @RequestParam String password,
            @RequestParam String captcha,
            HttpSession session,
            Model model
    ) {
        String expectedCode = (String) session.getAttribute(SessionKeys.CAPTCHA_CODE);
        Long expireAt = (Long) session.getAttribute(SessionKeys.CAPTCHA_EXPIRE_AT);
        // One-time verification: consume immediately to prevent replay
        session.removeAttribute(SessionKeys.CAPTCHA_CODE);
        session.removeAttribute(SessionKeys.CAPTCHA_EXPIRE_AT);

        if (expectedCode == null || expireAt == null || Instant.now().toEpochMilli() > expireAt) {
            model.addAttribute("error", "验证码已过期，请点击验证码刷新");
            model.addAttribute("username", username);
            return "login";
        }
        if (captcha == null || !expectedCode.equalsIgnoreCase(captcha.trim())) {
            model.addAttribute("error", "验证码不正确");
            model.addAttribute("username", username);
            return "login";
        }

        SysUser user = sysUserMapper.selectOne(new LambdaQueryWrapper<SysUser>()
                .eq(SysUser::getUsername, username.trim()));
        if (user == null || !passwordEncoder.matches(password, user.getSalt(), user.getPasswordHash())) {
            model.addAttribute("error", "账号或密码错误");
            model.addAttribute("username", username);
            return "login";
        }

        session.setAttribute(SessionKeys.USER_ID, user.getId());
        session.setAttribute(SessionKeys.USERNAME, user.getUsername());
        session.setAttribute(SessionKeys.NICKNAME, user.getNickname());
        session.setAttribute(SessionKeys.ROLE, user.getRole());
        return "redirect:/";
    }

    @PostMapping("/auth/logout")
    public String logout(HttpSession session) {
        session.invalidate();
        return "redirect:/login";
    }

    @PostMapping("/api/user/password")
    @ResponseBody
    public Map<String, Object> changePassword(
            @RequestBody Map<String, String> body,
            HttpSession session
    ) {
        Long userId = (Long) session.getAttribute(SessionKeys.USER_ID);
        String oldPwd = body.getOrDefault("oldPassword", "");
        String newPwd = body.getOrDefault("newPassword", "");
        if (newPwd.length() < 6) {
            return Map.of("success", false, "message", "新密码长度不能少于 6 位");
        }
        SysUser user = sysUserMapper.selectById(userId);
        if (user == null || !passwordEncoder.matches(oldPwd, user.getSalt(), user.getPasswordHash())) {
            return Map.of("success", false, "message", "原密码不正确");
        }
        String newSalt = passwordEncoder.generateSalt();
        user.setSalt(newSalt);
        user.setPasswordHash(passwordEncoder.hash(newPwd, newSalt));
        sysUserMapper.updateById(user);
        return Map.of("success", true, "message", "密码已更新");
    }
}
