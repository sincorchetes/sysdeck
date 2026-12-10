#!/bin/sh
read cookie
echo "PAM_TEXT_INFO user=$1 cookie=$cookie"
echo SUCCESS
