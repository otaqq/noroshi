# PHP for development and tests; the default is the lowest supported version
ARG PHP_VERSION=7.4
FROM php:${PHP_VERSION}-cli-alpine
RUN docker-php-ext-install mysqli
COPY --from=composer:2 /usr/bin/composer /usr/bin/composer
ENV COMPOSER_HOME=/tmp/composer
WORKDIR /app
# mise runs it as the host user (docker run -u); without -u it does not run as root
USER 65532:65532
