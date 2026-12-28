export THREADLANE_WORKSPACE ?= $(CURDIR)
export PATH := $(HOME)/.blood/bin:$(PATH)
ifeq ($(shell uname -s),Darwin)
export BLOOD_CC ?= /usr/bin/clang
endif

.PHONY: run build check test fetch
# Not `blood run`: that removes its program afterwards, and the hub still needs it.
run: build
	cd blood && ./threadlane

build: fetch
	cd blood && blood build -o threadlane

check: fetch
	cd blood && blood check && blood lint

test: fetch
	cd blood && blood test

fetch:
	cd blood && blood pkg fetch
