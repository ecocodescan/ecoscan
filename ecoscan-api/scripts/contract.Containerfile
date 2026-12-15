FROM docker.io/library/python:3.14-slim-trixie
RUN pip install --no-cache-dir schemathesis==4.35.3 'jsonschema>=4.26.0'
WORKDIR /contracts
USER 65534
ENTRYPOINT ["st"]
