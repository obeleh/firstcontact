FROM debian:bookworm-slim
COPY --chmod=755 first-contact /usr/local/bin/first-contact
USER 65532:65532
EXPOSE 4762/tcp
ENTRYPOINT ["/usr/local/bin/first-contact","--server"]
CMD ["0.0.0.0:4762"]
