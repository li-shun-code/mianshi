package com.mianshi.config;

import com.baomidou.mybatisplus.annotation.DbType;
import com.baomidou.mybatisplus.core.handlers.MetaObjectHandler;
import com.baomidou.mybatisplus.core.incrementer.DefaultIdentifierGenerator;
import com.baomidou.mybatisplus.core.incrementer.IdentifierGenerator;
import com.baomidou.mybatisplus.extension.plugins.MybatisPlusInterceptor;
import com.baomidou.mybatisplus.extension.plugins.inner.PaginationInnerInterceptor;
import org.apache.ibatis.reflection.MetaObject;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;

import java.time.LocalDateTime;
import java.time.format.DateTimeFormatter;

@Configuration
public class MybatisPlusConfig {

    public static final DateTimeFormatter ISO_FORMATTER = DateTimeFormatter.ISO_LOCAL_DATE_TIME;

    /**
     * 显式指定固定 workerId/dataCenterId，避免 MyBatis-Plus 3.5.9 在 Docker 容器内
     * 初始化默认雪花算法时调用 NetUtils.findFirstNonLoopbackAddress() 抛出 Unable to retrieve localhost。
     */
    @Bean
    public IdentifierGenerator identifierGenerator() {
        return new DefaultIdentifierGenerator(1L, 1L);
    }

    @Bean
    public MybatisPlusInterceptor mybatisPlusInterceptor() {
        MybatisPlusInterceptor interceptor = new MybatisPlusInterceptor();
        interceptor.addInnerInterceptor(new PaginationInnerInterceptor(DbType.SQLITE));
        return interceptor;
    }

    @Bean
    public MetaObjectHandler metaObjectHandler() {
        return new MetaObjectHandler() {
            @Override
            public void insertFill(MetaObject metaObject) {
                String now = LocalDateTime.now().format(ISO_FORMATTER);
                this.strictInsertFill(metaObject, "createdAt", String.class, now);
                this.strictInsertFill(metaObject, "updatedAt", String.class, now);
            }

            @Override
            public void updateFill(MetaObject metaObject) {
                String now = LocalDateTime.now().format(ISO_FORMATTER);
                this.strictUpdateFill(metaObject, "updatedAt", String.class, now);
            }
        };
    }
}
