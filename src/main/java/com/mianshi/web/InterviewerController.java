package com.mianshi.web;

import com.mianshi.auth.SessionKeys;
import com.mianshi.service.InterviewerService;
import jakarta.servlet.http.HttpSession;
import lombok.RequiredArgsConstructor;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.*;

import java.util.List;
import java.util.Map;

@Controller
@RequiredArgsConstructor
public class InterviewerController {

    private final InterviewerService interviewerService;

    @GetMapping("/interviewers")
    public String page(HttpSession session, Model model) {
        model.addAttribute("activeNav", "interviewers");
        model.addAttribute("nickname", session.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", session.getAttribute(SessionKeys.USERNAME));
        return "interviewers";
    }

    @GetMapping("/api/interviewers")
    @ResponseBody
    public List<InterviewerService.InterviewerView> list() {
        return interviewerService.listAllViews();
    }

    @PostMapping("/api/interviewers")
    @ResponseBody
    public InterviewerService.InterviewerView create(@RequestBody InterviewerService.InterviewerSaveRequest req) {
        return interviewerService.create(req);
    }

    @PutMapping("/api/interviewers/{id}")
    @ResponseBody
    public InterviewerService.InterviewerView update(
            @PathVariable Long id,
            @RequestBody InterviewerService.InterviewerSaveRequest req
    ) {
        return interviewerService.update(id, req);
    }

    @PostMapping("/api/interviewers/{id}/duplicate")
    @ResponseBody
    public InterviewerService.InterviewerView duplicate(@PathVariable Long id) {
        return interviewerService.duplicate(id);
    }

    @DeleteMapping("/api/interviewers/{id}")
    @ResponseBody
    public Map<String, Object> delete(@PathVariable Long id) {
        interviewerService.delete(id);
        return Map.of("success", true);
    }
}
