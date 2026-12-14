package com.mianshi.resume;

import com.fasterxml.jackson.annotation.JsonIgnoreProperties;
import lombok.AllArgsConstructor;
import lombok.Builder;
import lombok.Data;
import lombok.NoArgsConstructor;

import java.util.ArrayList;
import java.util.List;

/**
 * 结构化简历内容模型（前后端编辑、AI 生成/优化、4 套模板渲染与多格式导出的统一数据源）
 */
@Data
@Builder
@NoArgsConstructor
@AllArgsConstructor
@JsonIgnoreProperties(ignoreUnknown = true)
public class ResumeContent {

    @Builder.Default
    private BasicInfo basicInfo = new BasicInfo();

    @Builder.Default
    private String summary = "";

    @Builder.Default
    private List<SkillGroup> skillGroups = new ArrayList<>();

    @Builder.Default
    private List<WorkExperience> workExperiences = new ArrayList<>();

    @Builder.Default
    private List<ProjectExperience> projectExperiences = new ArrayList<>();

    @Builder.Default
    private List<Education> educations = new ArrayList<>();

    @Builder.Default
    private List<String> certifications = new ArrayList<>();

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    @JsonIgnoreProperties(ignoreUnknown = true)
    public static class BasicInfo {
        @Builder.Default private String name = "";
        @Builder.Default private String title = "";
        @Builder.Default private String phone = "";
        @Builder.Default private String email = "";
        @Builder.Default private String location = "";
        @Builder.Default private String website = "";
        @Builder.Default private String yearsOfExp = "";
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    @JsonIgnoreProperties(ignoreUnknown = true)
    public static class SkillGroup {
        @Builder.Default private String category = "";
        @Builder.Default private List<String> items = new ArrayList<>();
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    @JsonIgnoreProperties(ignoreUnknown = true)
    public static class WorkExperience {
        @Builder.Default private String company = "";
        @Builder.Default private String role = "";
        @Builder.Default private String period = "";
        @Builder.Default private String location = "";
        @Builder.Default private List<String> highlights = new ArrayList<>();
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    @JsonIgnoreProperties(ignoreUnknown = true)
    public static class ProjectExperience {
        @Builder.Default private String name = "";
        @Builder.Default private String role = "";
        @Builder.Default private String period = "";
        @Builder.Default private String techStack = "";
        @Builder.Default private String description = "";
        @Builder.Default private List<String> highlights = new ArrayList<>();
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    @JsonIgnoreProperties(ignoreUnknown = true)
    public static class Education {
        @Builder.Default private String school = "";
        @Builder.Default private String degree = "";
        @Builder.Default private String major = "";
        @Builder.Default private String period = "";
        @Builder.Default private String honors = "";
    }

    public static ResumeContent createDefaultSample() {
        return ResumeContent.builder()
                .basicInfo(BasicInfo.builder()
                        .name("候选人")
                        .title("高级 Java 后端开发工程师")
                        .phone("请填写联系电话")
                        .email("请填写联系邮箱")
                        .location("上海")
                        .website("github.com/username")
                        .yearsOfExp("5年经验")
                        .build())
                .summary("5 年高并发互联网后端研发经验，精通 Java 21、Spring Boot、分布式缓存与消息队列，主导过核心交易链路重构，峰值 QPS 提升 3 倍。")
                .skillGroups(new ArrayList<>(List.of(
                        SkillGroup.builder().category("后端核心").items(new ArrayList<>(List.of("Java 21", "Spring Boot 3", "MyBatis-Plus", "Netty"))).build(),
                        SkillGroup.builder().category("存储与中间件").items(new ArrayList<>(List.of("MySQL", "Redis Cluster", "Kafka", "Elasticsearch"))).build()
                )))
                .workExperiences(new ArrayList<>(List.of(
                        WorkExperience.builder()
                                .company("星辰科技有限公司")
                                .role("高级后端开发工程师")
                                .period("2022.03 - 至今")
                                .location("上海")
                                .highlights(new ArrayList<>(List.of(
                                        "主导订单中心高并发改造，引入多级缓存与异步削峰机制，核心接口 P99 延迟从 320ms 降至 45ms。",
                                        "设计并落地分布式幂等与对账组件，支撑日均 500 万笔交易，资损率为 0。"
                                )))
                                .build()
                )))
                .projectExperiences(new ArrayList<>(List.of(
                        ProjectExperience.builder()
                                .name("高并发秒杀与库存扣减引擎")
                                .role("核心架构负责人")
                                .period("2023.06 - 2024.02")
                                .techStack("Java 21 / Redis Lua / Kafka / MySQL")
                                .description("面向大促场景的实时库存防超卖与异步落库系统。")
                                .highlights(new ArrayList<>(List.of(
                                        "采用 Redis Lua 脚本原子预扣减 + Kafka 批量聚合落库，单机峰值吞吐达 1.8 万 TPS。",
                                        "设计热点 SKU 本地缓存与令牌桶限流策略，大促期间零超卖、零宕机。"
                                )))
                                .build()
                )))
                .educations(new ArrayList<>(List.of(
                        Education.builder()
                                .school("华东理工大学")
                                .degree("本科")
                                .major("计算机科学与技术")
                                .period("2016.09 - 2020.06")
                                .honors("校级一等奖学金")
                                .build()
                )))
                .certifications(new ArrayList<>(List.of("云计算架构师认证", "CET-6")))
                .build();
    }

    public void normalize() {
        if (basicInfo == null) basicInfo = new BasicInfo();
        if (summary == null) summary = "";
        if (skillGroups == null) skillGroups = new ArrayList<>();
        if (workExperiences == null) workExperiences = new ArrayList<>();
        if (projectExperiences == null) projectExperiences = new ArrayList<>();
        if (educations == null) educations = new ArrayList<>();
        if (certifications == null) certifications = new ArrayList<>();
        for (SkillGroup sg : skillGroups) {
            if (sg.getItems() == null) sg.setItems(new ArrayList<>());
        }
        for (WorkExperience we : workExperiences) {
            if (we.getHighlights() == null) we.setHighlights(new ArrayList<>());
        }
        for (ProjectExperience pe : projectExperiences) {
            if (pe.getHighlights() == null) pe.setHighlights(new ArrayList<>());
        }
    }

    public String toPlainText() {
        normalize();
        StringBuilder sb = new StringBuilder();
        sb.append(basicInfo.getName());
        if (!basicInfo.getTitle().isBlank()) sb.append(" | ").append(basicInfo.getTitle());
        if (!basicInfo.getYearsOfExp().isBlank()) sb.append(" | ").append(basicInfo.getYearsOfExp());
        sb.append("\n");
        List<String> contacts = new ArrayList<>();
        if (!basicInfo.getPhone().isBlank()) contacts.add("电话: " + basicInfo.getPhone());
        if (!basicInfo.getEmail().isBlank()) contacts.add("邮箱: " + basicInfo.getEmail());
        if (!basicInfo.getLocation().isBlank()) contacts.add("城市: " + basicInfo.getLocation());
        if (!basicInfo.getWebsite().isBlank()) contacts.add("主页: " + basicInfo.getWebsite());
        if (!contacts.isEmpty()) sb.append(String.join(" | ", contacts)).append("\n");

        if (!summary.isBlank()) {
            sb.append("\n【个人简介】\n").append(summary).append("\n");
        }
        if (!skillGroups.isEmpty()) {
            sb.append("\n【专业技能】\n");
            for (SkillGroup sg : skillGroups) {
                sb.append("- ").append(sg.getCategory()).append(": ").append(String.join(", ", sg.getItems())).append("\n");
            }
        }
        if (!workExperiences.isEmpty()) {
            sb.append("\n【工作经历】\n");
            for (WorkExperience we : workExperiences) {
                sb.append(we.getCompany()).append(" | ").append(we.getRole()).append(" | ").append(we.getPeriod()).append("\n");
                for (String h : we.getHighlights()) {
                    sb.append("  * ").append(h).append("\n");
                }
            }
        }
        if (!projectExperiences.isEmpty()) {
            sb.append("\n【项目经历】\n");
            for (ProjectExperience pe : projectExperiences) {
                sb.append(pe.getName()).append(" | ").append(pe.getRole()).append(" | ").append(pe.getPeriod());
                if (!pe.getTechStack().isBlank()) sb.append(" | 技术栈: ").append(pe.getTechStack());
                sb.append("\n");
                if (!pe.getDescription().isBlank()) sb.append("  简介: ").append(pe.getDescription()).append("\n");
                for (String h : pe.getHighlights()) {
                    sb.append("  * ").append(h).append("\n");
                }
            }
        }
        if (!educations.isEmpty()) {
            sb.append("\n【教育背景】\n");
            for (Education ed : educations) {
                sb.append(ed.getSchool()).append(" | ").append(ed.getMajor()).append(" | ").append(ed.getDegree())
                        .append(" | ").append(ed.getPeriod());
                if (!ed.getHonors().isBlank()) sb.append(" | ").append(ed.getHonors());
                sb.append("\n");
            }
        }
        if (!certifications.isEmpty()) {
            sb.append("\n【证书与荣誉】\n");
            for (String c : certifications) {
                sb.append("- ").append(c).append("\n");
            }
        }
        return sb.toString().trim();
    }
}
