FROM docker.io/library/node:26-bookworm
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci && node node_modules/@playwright/test/cli.js install --with-deps chromium firefox webkit
COPY . .
CMD ["npm","run","test:e2e"]
