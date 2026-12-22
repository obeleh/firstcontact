FROM debian:bookworm-slim
COPY --chmod=755 first-contact /usr/local/bin/first-contact
COPY assets/maps/ /opt/first-contact/assets/maps/
WORKDIR /opt/first-contact
USER 65532:65532
EXPOSE 4762/tcp 4762/udp
ENTRYPOINT ["/usr/local/bin/first-contact","--server"]
CMD ["0.0.0.0:4762"]
