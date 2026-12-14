package com.mianshi.web;

import com.mianshi.auth.SessionKeys;
import com.mianshi.service.InterviewerService;
import com.mianshi.service.LlmConfigService;
import jakarta.servlet.http.HttpSession;
import lombok.RequiredArgsConstructor;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestParam;

@Controller
@RequiredArgsConstructor
public class PageController {

    private final InterviewerService interviewerService;
    private final LlmConfigService llmConfigService;

    @GetMapping("/")
    public String index(
            @RequestParam(required = false) Long resumeId,
            @RequestParam(required = false) Long versionId,
            HttpSession session,
            Model model
    ) {
        model.addAttribute("activeNav", "home");
        model.addAttribute("nickname", session.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", session.getAttribute(SessionKeys.USERNAME));
        model.addAttribute("interviewers", interviewerService.listAllViews());
        model.addAttribute("llmModel", llmConfigService.resolveRuntimeConfig().model());
        model.addAttribute("presetResumeId", resumeId);
        model.addAttribute("presetVersionId", versionId);
        return "index";
    }
}
