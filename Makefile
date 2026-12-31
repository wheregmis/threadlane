export THREADLANE_WORKSPACE ?= $(CURDIR)
export PATH := $(HOME)/.blood/bin:$(PATH)
BLOOD_RUN := python3 -B scripts/blood_cache.py run --
ifeq ($(shell uname -s),Darwin)
export BLOOD_CC ?= /usr/bin/clang
endif

.PHONY: run build check test fetch prune-cache
# Not `blood run`: that removes its program afterwards, and the hub still needs it.
run: build
	cd blood && ./threadlane

build: fetch
	$(BLOOD_RUN) scripts/build-blood.sh

check: fetch
	$(BLOOD_RUN) sh -ec 'cd blood && blood check && blood lint'

test: fetch
	python3 -B scripts/test-blood-cache.py
	$(BLOOD_RUN) sh -ec 'cd blood && blood test'

fetch:
	$(BLOOD_RUN) sh -ec 'cd blood && blood pkg fetch'

prune-cache:
	python3 -B scripts/blood_cache.py prune --max-gb 4
