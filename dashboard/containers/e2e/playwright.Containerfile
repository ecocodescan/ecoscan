# Alpine Linux Playwright runner Containerfile for Podman HTTPS + PQC E2E integration

FROM docker.io/library/node:26-alpine

RUN apk add --no-cache \
      chromium \
      nss \
      freetype \
      harfbuzz \
      ca-certificates \
      ttf-freefont \
      font-noto-emoji \
      curl

ENV PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 \
    PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH=/usr/bin/chromium-browser \
    CI=true

WORKDIR /app

COPY package.json package-lock.json .nvmrc ./
RUN npm ci

COPY tsconfig*.json vite.config.ts tailwind.config.ts postcss.config.js vitest*.ts ./
COPY index.html .env* ./
COPY scripts ./scripts
COPY public ./public
COPY src ./src
COPY tests ./tests
COPY playwright ./playwright

CMD ["sh", "-c", "if [ -f /etc/ecoscan-certs/ecoscan-root-ca.crt ]; then cp /etc/ecoscan-certs/ecoscan-root-ca.crt /usr/local/share/ca-certificates/ecoscan-root-ca.crt && update-ca-certificates; fi && NODE_EXTRA_CA_CERTS=/etc/ecoscan-certs/ecoscan-root-ca.crt npm run test:e2e"]
