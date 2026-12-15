FROM docker.io/library/eclipse-temurin:25-jre AS java
FROM docker.io/library/alpine:3.25 AS driver
RUN wget -q -O /postgres.jar https://repo.maven.apache.org/maven2/org/postgresql/postgresql/42.7.15/postgresql-42.7.15.jar && \
    echo "9776fca62dfc84f312d5c1aff9791f6f3cf56d518a8eca4a3a8dca7a95ef8881  /postgres.jar" | sha256sum -c -
FROM docker.io/liquibase/liquibase:5.0.5
COPY --from=java /opt/java/openjdk /opt/java/hybrid
COPY --from=driver /postgres.jar /liquibase/lib/postgresql.jar
ENV JAVA_HOME=/opt/java/hybrid PATH="/opt/java/hybrid/bin:$PATH" \
    JAVA_TOOL_OPTIONS="-Djdk.tls.client.protocols=TLSv1.3 -Djdk.tls.namedGroups=X25519MLKEM768" \
    LIQUIBASE_SEARCH_PATH="/liquibase" LIQUIBASE_ANALYTICS_ENABLED=false DB_SSL_MODE=verify-full
WORKDIR /liquibase
COPY --chown=liquibase:liquibase db /liquibase/db
COPY --chown=liquibase:liquibase scripts/entrypoint.sh /liquibase/ecoscan-entrypoint.sh
USER liquibase
ENTRYPOINT ["sh", "/liquibase/ecoscan-entrypoint.sh"]
CMD []
